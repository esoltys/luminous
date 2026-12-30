//! One opened track: probing, decoding and shaping its packets.

use crate::{
    aac,
    decode::DecodeSession,
    extension_from_location,
    resample::{convert_channels, Resampler},
    source::{self, ProbedTrack},
    timeline::TimelineWriter,
    AudioEvent, AudioShared, IcyHeaders, InputInfo, OpenedSource, SourceOpener, Track,
};
use std::sync::mpsc;
use symphonia::core::{
    codecs::audio::AudioDecoder, errors::Error as SymphoniaError, formats::FormatReader,
};

/// A fully opened, probed, decode-ready track.
pub(super) struct ActiveTrack {
    pub(super) spec: Track,
    pub(super) format: Box<dyn FormatReader>,
    pub(super) decoder: Box<dyn AudioDecoder>,
    pub(super) stream_track_id: u32,
    pub(super) src_rate: u32,
    pub(super) src_channels: usize,
    pub(super) src_bits_per_sample: Option<u32>,
    pub(super) resampler: Resampler,
    pub(super) start_ns: u64,
    /// Hard decode cutoff (CUE end boundary); always `None` for live streams.
    pub(super) end_ns: Option<u64>,
    /// Where `AboutToFinish` is measured from: the CUE end boundary if set,
    /// otherwise the tagged track length; always `None` for live streams.
    pub(super) about_end_ns: Option<u64>,
    /// Decoded-stream position (source timeline), advanced per packet.
    pub(super) decoded_pos_ns: u64,
    pub(super) about_to_finish_sent: bool,
    pub(super) eof: bool,
    /// Transport-reported Icecast/Shoutcast station headers, if any (#2002).
    #[allow(dead_code)]
    pub(super) icy_headers: Option<IcyHeaders>,
    /// Live in-stream `StreamTitle` updates from an ICY reader (#2002),
    /// forwarded as [`AudioEvent::StreamTitle`] by the decode loop (#2008).
    pub(super) metadata_rx: Option<mpsc::Receiver<String>>,
    /// Decoded input stage details for this track. Held per-track rather than
    /// written directly to `AudioShared` from `decode_track_packet` so an
    /// outgoing crossfade tail never overwrites the incoming track's format.
    pub(super) input_info: InputInfo,
    /// Set when `decode_track_packet` updates `input_info` mid-stream.
    pub(super) input_changed: bool,
}

pub(super) fn display_format_name(codec: &str) -> String {
    match codec {
        "mp3" => "MP3".to_string(),
        "flac" => "FLAC".to_string(),
        "vorbis" => "Vorbis".to_string(),
        "opus" => "Opus".to_string(),
        "speex" => "Speex".to_string(),
        "aac" => "AAC".to_string(),
        "alac" => "ALAC".to_string(),
        "wavpack" => "WavPack".to_string(),
        "musepack" | "mpc" => "Musepack".to_string(),
        "trueaudio" | "tta" => "TrueAudio".to_string(),
        "monkeys_audio" | "ape" => "Monkey's Audio".to_string(),
        "wma" | "wmav1" | "wmav2" => "WMA/ASF".to_string(),
        s if s.starts_with("pcm_") => "PCM".to_string(),
        other => other.to_ascii_uppercase(),
    }
}

pub(super) fn build_input_info(
    track_id: i64,
    decoder: &dyn symphonia::core::codecs::audio::AudioDecoder,
    sample_rate: u32,
    channels: usize,
    bits_per_sample: Option<u32>,
) -> InputInfo {
    input_info_from_codec(
        track_id,
        decoder.codec_info(),
        sample_rate,
        channels,
        bits_per_sample,
    )
}

pub(super) fn input_info_from_codec(
    track_id: i64,
    info: &symphonia::core::codecs::CodecInfo,
    sample_rate: u32,
    channels: usize,
    bits_per_sample: Option<u32>,
) -> InputInfo {
    let codec = info.short_name.to_string();
    let format = display_format_name(&codec);
    let is_full_he_aac = aac::is_full_he_aac_decoder(info.long_name);
    let aac_core_only =
        codec == "aac" && !is_full_he_aac && sample_rate <= aac::HE_AAC_MAX_CORE_RATE;
    let decoder_name = if is_full_he_aac {
        info.long_name.to_string()
    } else if codec == "opus" {
        "libopus (via Symphonia)".to_string()
    } else {
        format!("Symphonia {format} decoder")
    };
    InputInfo {
        track_id,
        codec,
        format,
        sample_rate,
        channels: channels as u16,
        bits_per_sample,
        decoder_name,
        aac_core_only,
    }
}

impl ActiveTrack {
    /// Recomputes `input_info` from the active decoder and marks
    /// `input_changed` if anything visible to the pipeline panel changed.
    pub(super) fn refresh_input_info(&mut self) {
        let updated = build_input_info(
            self.spec.id,
            &*self.decoder,
            self.src_rate,
            self.src_channels,
            self.src_bits_per_sample,
        );
        if updated != self.input_info {
            self.input_info = updated;
            self.input_changed = true;
        }
    }

    /// Resample to `rate`/`channels` from here on (the track hasn't been
    /// decoded yet, so there's no resampler state to keep).
    pub(super) fn retarget(&mut self, rate: u32, channels: u16) {
        self.resampler = Resampler::new(self.src_rate, rate, channels as usize);
    }

    pub(super) fn open(
        open_source: &SourceOpener,
        spec: Track,
        start_nanosec: u64,
        target_rate: u32,
        target_channels: usize,
    ) -> Result<Self, String> {
        if spec.location.is_empty() {
            return Err("Track has no playable location".to_string());
        }
        let OpenedSource {
            reader: source,
            mime_type,
            icy_headers,
            metadata_rx,
        } = open_source(&spec.location)?;
        // The location's own extension wins; a stream URL has none, so the
        // spec's hint stands in.
        let extension = extension_from_location(&spec.location).or(spec.extension_hint.as_deref());
        let ProbedTrack {
            mut format,
            mut decoder,
            track_id,
            sample_rate: src_rate,
            channels: src_channels,
            bits_per_sample: src_bits_per_sample,
        } = ProbedTrack::open(source, extension, mime_type.as_deref())?;

        // Live streams are non-seekable; ignore any initial seek offset.
        let effective_start_ns = if spec.live { 0 } else { start_nanosec };
        if effective_start_ns > 0 {
            let target_time = symphonia::core::units::Time::from_nanos(effective_start_ns as i64);
            match format.seek(
                symphonia::core::formats::SeekMode::Accurate,
                symphonia::core::formats::SeekTo::Time {
                    time: target_time,
                    track_id: Some(track_id),
                },
            ) {
                Ok(_) => decoder.reset(),
                Err(e) => log::warn!("Initial seek to {effective_start_ns}ns failed: {e:?}"),
            }
        }

        let end_ns = if spec.live {
            None
        } else {
            spec.end_ns.filter(|&ns| ns > 0)
        };
        let about_end_ns = if spec.live {
            None
        } else {
            end_ns.or(spec.length_ns)
        };

        let input_info = build_input_info(
            spec.id,
            &*decoder,
            src_rate,
            src_channels,
            src_bits_per_sample,
        );

        Ok(Self {
            spec,
            format,
            decoder,
            stream_track_id: track_id,
            src_rate,
            src_channels,
            src_bits_per_sample,
            resampler: Resampler::new(src_rate, target_rate, target_channels),
            start_ns: effective_start_ns,
            end_ns,
            about_end_ns,
            decoded_pos_ns: effective_start_ns,
            about_to_finish_sent: false,
            eof: false,
            icy_headers,
            metadata_rx,
            input_info,
            input_changed: false,
        })
    }
}

/// Forwards the newest `StreamTitle` the track's ICY reader has queued since
/// the last iteration as [`AudioEvent::StreamTitle`] (#2008). Runs on the
/// decode thread, so it is checked even while the ring buffer is full.
pub(super) fn forward_stream_title(track: &ActiveTrack, shared: &AudioShared) {
    if let Some(title) = track
        .metadata_rx
        .as_ref()
        .and_then(|rx| rx.try_iter().last())
    {
        shared.emit(AudioEvent::StreamTitle {
            track_id: track.spec.id,
            title,
        });
    }
}

/// Everything between a decoded chunk of the current track and the ring buffer: the transition's
/// tempo match, the outgoing tail's mix, the user's speed stage, and the position bookkeeping.
/// Returns the samples to push.
pub(super) fn shape_chunk(
    session: &mut DecodeSession,
    timeline: &mut TimelineWriter,
    mut resampled: Vec<f32>,
) -> Vec<f32> {
    let channels = session.target_channels as usize;
    // The incoming track of a transition is tempo-matched before the mix, so the overlap lines
    // up with the outgoing tail. `input_samples` is what the track's own timeline advanced by.
    let input_samples = resampled.len() as u64;
    let mut matched = false;
    if let Some(glide) = session.transit.glide.as_mut() {
        let (stretched, done) = glide.process(
            resampled,
            session.transit.outgoing.is_some(),
            session.target_sample_rate,
            channels,
        );
        resampled = stretched;
        matched = true;
        if done {
            session.transit.glide = None;
        }
    }

    if let Some(tail) = session.transit.outgoing.as_mut() {
        if tail.mix_into(&mut resampled, channels) {
            session.transit.outgoing = None;
        }
    }

    // Samples going into the speed stage, before it changes the length.
    let timeline_samples = resampled.len() as u64;
    let resampled = session.speed.process(
        resampled,
        session.target_sample_rate,
        session.target_channels as usize,
    );
    session.pushed_samples += timeline_samples;
    if matched && input_samples != timeline_samples {
        // The tempo match changed how much audio this stretch of the track took; put the
        // position back on the track's own timeline once playback reaches it.
        let delta = input_samples as i64 - timeline_samples as i64;
        timeline.adjust(session.pushed_samples, delta);
    }
    resampled
}

/// Result of reading and decoding one packet of an `ActiveTrack`.
pub(super) enum PacketStep {
    /// Output-format samples (target channel count and rate), ready to push.
    Samples(Vec<f32>),
    /// Nothing to push this time: a packet of another stream, a recoverable
    /// decode error, or end of track (`track.eof` is set).
    Skip,
    /// The decoder failed unrecoverably.
    DecoderFailed,
    /// Reading the container failed; carries the message for `AudioEvent::Error`.
    ReadFailed(String),
}

/// Read and decode one packet of `track`: CUE end-boundary truncation,
/// channel conversion and resampling to the output format. Sets `track.eof`
/// at the end of the stream or the CUE boundary. Shared by the current track
/// and the outgoing tail of a crossfade.
pub(super) fn decode_track_packet(track: &mut ActiveTrack, target_channels: usize) -> PacketStep {
    match track.format.next_packet() {
        Ok(Some(packet)) => {
            if packet.track_id != track.stream_track_id {
                return PacketStep::Skip;
            }
            match track.decoder.decode(&packet) {
                Ok(decoded) => {
                    // A decoder can settle on its real output format only
                    // after a few packets (HE-AAC through Media Foundation,
                    // #2011); follow it rather than resample at a stale rate.
                    let spec = decoded.spec();
                    let (rate, channels) = (spec.rate(), spec.channels().count());
                    let mut sample_vec: Vec<f32> = Vec::new();
                    decoded.copy_to_vec_interleaved(&mut sample_vec);
                    if rate != track.src_rate || channels != track.src_channels {
                        track.src_rate = rate;
                        track.src_channels = channels;
                        track.resampler =
                            Resampler::new(rate, track.resampler.to_rate, target_channels);
                        track.refresh_input_info();
                    }
                    let mut samples: &[f32] = &sample_vec;

                    // Enforce the CUE end boundary (`end_nanosec`):
                    // truncate the packet at the cut and treat the
                    // remainder of the file as EOF.
                    let frames = samples.len() / track.src_channels;
                    let packet_ns =
                        (frames as f64 * 1_000_000_000.0 / track.src_rate as f64) as u64;
                    if let Some(end_ns) = track.end_ns {
                        if track.decoded_pos_ns >= end_ns {
                            track.eof = true;
                            return PacketStep::Skip;
                        }
                        if track.decoded_pos_ns + packet_ns > end_ns {
                            let keep_frames =
                                ((end_ns - track.decoded_pos_ns) as f64 * track.src_rate as f64
                                    / 1_000_000_000.0) as usize;
                            samples = &samples[..keep_frames * track.src_channels];
                            track.eof = true;
                        }
                    }
                    track.decoded_pos_ns += packet_ns;

                    let channel_converted =
                        convert_channels(samples, track.src_channels, target_channels);
                    PacketStep::Samples(track.resampler.resample(&channel_converted))
                }
                Err(SymphoniaError::DecodeError(_)) => PacketStep::Skip,
                Err(SymphoniaError::ResetRequired) => {
                    track.decoder.reset();
                    PacketStep::Skip
                }
                Err(_) => PacketStep::DecoderFailed,
            }
        }
        Err(SymphoniaError::ResetRequired) => {
            // Chained Ogg streams (common on Icecast Vorbis/Opus radio stations)
            // start a new logical bitstream with a new serial number / track_id
            // at song boundaries (#2002). Re-bind to the new default audio track.
            match ProbedTrack::build_decoder_for_default_track(
                &*track.format,
                &symphonia::core::codecs::audio::AudioDecoderOptions::default(),
            ) {
                Ok(source::DefaultTrackDecoder {
                    decoder,
                    track_id,
                    sample_rate,
                    channels,
                    ..
                }) => {
                    track.decoder = decoder;
                    track.stream_track_id = track_id;
                    if sample_rate != track.src_rate || channels != track.src_channels {
                        track.src_rate = sample_rate;
                        track.src_channels = channels;
                        track.resampler =
                            Resampler::new(sample_rate, track.resampler.to_rate, target_channels);
                    }
                    track.refresh_input_info();
                    PacketStep::Skip
                }
                Err(message) => PacketStep::ReadFailed(message),
            }
        }
        Ok(None) if track.spec.live => {
            PacketStep::ReadFailed("Live stream disconnected".to_string())
        }
        Ok(None) => {
            track.eof = true;
            PacketStep::Skip
        }
        Err(SymphoniaError::IoError(ref e))
            if e.kind() == std::io::ErrorKind::UnexpectedEof && !track.spec.live =>
        {
            track.eof = true;
            PacketStep::Skip
        }
        Err(e) => PacketStep::ReadFailed(format!("Decode error: {e}")),
    }
}
