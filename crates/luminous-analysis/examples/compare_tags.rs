//! Compares tagged BPM and key values in a TSV (`id\tartist\talbum\ttitle\tbpm\tkey\tpath`)
//! against `luminous_analysis::analyze_musical_properties`.
//!
//! `compare_tags <tagged_songs.tsv> [--cache <dir>] [--threads <n>]`. With `--cache`, each
//! track's decoded mono PCM is kept in `<dir>/<id>.pcm` (sample rate as a little-endian `u32`,
//! then `f32` samples), so repeat runs skip decoding (the dataset lives on a network share).
//! Tracks are analysed in parallel (`--threads 1` for stable timings); the summary reports the
//! total analysis time.

use luminous_analysis::{analyze_musical_properties, decode_mono, KeySignature, MusicalAnalysis};
use luminous_audio::OfflineDecoder;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Row {
    id: String,
    artist: String,
    album: String,
    title: String,
    tag_bpm: f32,
    tag_key: String,
    path: PathBuf,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let tsv_path = args
        .next()
        .expect("usage: compare_tags <tagged_songs.tsv> [--cache <dir>] [--threads <n>]");
    let mut cache: Option<PathBuf> = None;
    let mut threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cache" => cache = Some(PathBuf::from(args.next().expect("--cache <dir>"))),
            "--threads" => {
                threads = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .expect("--threads <n>")
            }
            other => panic!("unknown argument {other}"),
        }
    }
    if let Some(dir) = &cache {
        fs::create_dir_all(dir).expect("create cache dir");
    }

    let rows: Vec<Row> = fs::read_to_string(&tsv_path)
        .expect("read tsv")
        .lines()
        .filter_map(|line| {
            let p: Vec<&str> = line.split('\t').collect();
            (p.len() >= 7).then(|| Row {
                id: p[0].to_string(),
                artist: p[1].to_string(),
                album: p[2].to_string(),
                title: p[3].to_string(),
                tag_bpm: p[4].parse().unwrap_or(0.0),
                tag_key: p[5].trim().to_string(),
                path: PathBuf::from(p[6]),
            })
        })
        .collect();

    // Analyse every track in parallel; results keep the TSV order.
    let results: Vec<Mutex<Option<(MusicalAnalysis, Duration)>>> =
        rows.iter().map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(row) = rows.get(i) else { break };
                let Some((samples, sr)) = load_pcm(row, cache.as_deref()) else {
                    continue;
                };
                let started = Instant::now();
                let analysis = analyze_musical_properties(&samples, sr);
                *results[i].lock().unwrap() = Some((analysis, started.elapsed()));
            });
        }
    });

    let mut bpm_total = 0usize;
    let mut bpm_none = 0usize;
    let mut bpm_exact_1 = 0usize; // within 1.0 BPM
    let mut bpm_within_2pct = 0usize;
    let mut bpm_half_or_double = 0usize;

    let mut key_total = 0usize;
    let mut key_unparsed = 0usize;
    let mut key_none = 0usize;
    let mut key_exact = 0usize;
    let mut key_relative = 0usize;
    let mut key_parallel = 0usize;
    let mut key_fifth = 0usize;

    let mut analysed = 0usize;
    let mut analysis_time = Duration::ZERO;

    println!("artist\talbum\ttitle\ttag_bpm\tdet_bpm\tbpm_status\ttag_key\tdet_key\tkey_status");

    for (row, result) in rows.iter().zip(results) {
        let Some((analysis, elapsed)) = result.into_inner().unwrap() else {
            continue;
        };
        analysed += 1;
        analysis_time += elapsed;
        let tag_bpm = row.tag_bpm;

        let det_bpm_str = analysis
            .bpm
            .map(|b| format!("{b:.1}"))
            .unwrap_or_else(|| "NONE".to_string());

        let bpm_status = if tag_bpm > 0.0 {
            bpm_total += 1;
            match analysis.bpm {
                None => {
                    bpm_none += 1;
                    "NONE".to_string()
                }
                Some(det) => {
                    let diff = (det - tag_bpm).abs();
                    let rel = diff / tag_bpm;
                    if diff <= 1.0 {
                        bpm_exact_1 += 1;
                        "EXACT(<=1)".to_string()
                    } else if rel <= 0.02 {
                        bpm_within_2pct += 1;
                        "CLOSE(<=2%)".to_string()
                    } else if ((det * 2.0 - tag_bpm).abs() / tag_bpm) <= 0.02 {
                        bpm_half_or_double += 1;
                        "HALF_TEMPO".to_string()
                    } else if ((det * 0.5 - tag_bpm).abs() / tag_bpm) <= 0.02 {
                        bpm_half_or_double += 1;
                        "DOUBLE_TEMPO".to_string()
                    } else {
                        format!("MISS({:+.1})", det - tag_bpm)
                    }
                }
            }
        } else {
            "-".to_string()
        };

        let det_key_str = analysis
            .key
            .map(|k| k.standard())
            .unwrap_or_else(|| "NONE".to_string());

        let key_status = if !row.tag_key.is_empty() {
            match KeySignature::parse(&row.tag_key) {
                None => {
                    key_unparsed += 1;
                    "UNPARSED_TAG".to_string()
                }
                Some(tag_k) => {
                    key_total += 1;
                    match analysis.key {
                        None => {
                            key_none += 1;
                            "NONE".to_string()
                        }
                        Some(det_k) => {
                            if det_k == tag_k {
                                key_exact += 1;
                                "EXACT".to_string()
                            } else if is_relative(tag_k, det_k) {
                                key_relative += 1;
                                "RELATIVE".to_string()
                            } else if tag_k.tonic() == det_k.tonic()
                                && tag_k.is_minor() != det_k.is_minor()
                            {
                                key_parallel += 1;
                                "PARALLEL".to_string()
                            } else if is_fifth(tag_k, det_k) {
                                key_fifth += 1;
                                "FIFTH".to_string()
                            } else {
                                "MISS".to_string()
                            }
                        }
                    }
                }
            }
        } else {
            "-".to_string()
        };

        let tag_bpm_str = if tag_bpm > 0.0 {
            format!("{tag_bpm:.1}")
        } else {
            "-".to_string()
        };
        let tag_key_disp = if row.tag_key.is_empty() {
            "-"
        } else {
            &row.tag_key
        };

        println!(
            "{}\t{}\t{}\t{tag_bpm_str}\t{det_bpm_str}\t{bpm_status}\t{tag_key_disp}\t{det_key_str}\t{key_status}",
            row.artist, row.album, row.title
        );
    }

    eprintln!("\n=== SUMMARY ===");
    eprintln!(
        "BPM (n={bpm_total}): exact<=1: {bpm_exact_1}, close<=2%: {bpm_within_2pct}, half/double: {bpm_half_or_double}, none: {bpm_none}, other_miss: {}",
        bpm_total - bpm_exact_1 - bpm_within_2pct - bpm_half_or_double - bpm_none
    );
    eprintln!(
        "KEY (n={key_total}, unparsed={key_unparsed}): exact: {key_exact}, relative: {key_relative}, parallel: {key_parallel}, fifth: {key_fifth}, none: {key_none}, other_miss: {}",
        key_total - key_exact - key_relative - key_parallel - key_fifth - key_none
    );
    eprintln!(
        "TIME: {analysed} tracks, analysis {:.2} s CPU total, {:.1} ms/track",
        analysis_time.as_secs_f64(),
        analysis_time.as_secs_f64() * 1000.0 / analysed.max(1) as f64
    );
}

/// Decoded mono PCM for `row`, read from (or written to) the cache when one is given.
fn load_pcm(row: &Row, cache: Option<&Path>) -> Option<(Vec<f32>, u32)> {
    let cached = cache.map(|dir| dir.join(format!("{}.pcm", row.id)));
    if let Some(bytes) = cached.as_ref().and_then(|p| fs::read(p).ok()) {
        let sr = u32::from_le_bytes(bytes[..4].try_into().ok()?);
        let (chunks, _) = bytes[4..].as_chunks::<4>();
        let samples = chunks.iter().map(|&b| f32::from_le_bytes(b)).collect();
        return Some((samples, sr));
    }
    let decoder = match OfflineDecoder::open_file(&row.path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("SKIP {} - {}: {e}", row.artist, row.title);
            return None;
        }
    };
    let (samples, sr) = decode_mono(decoder);
    if let Some(path) = cached {
        let mut bytes = Vec::with_capacity(4 + samples.len() * 4);
        bytes.extend_from_slice(&sr.to_le_bytes());
        for s in &samples {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        // Write then rename, so an interrupted run never leaves a truncated track behind.
        let partial = path.with_extension("partial");
        fs::write(&partial, bytes).expect("write cache");
        fs::rename(&partial, path).expect("finish cache entry");
    }
    Some((samples, sr))
}

fn is_relative(a: KeySignature, b: KeySignature) -> bool {
    if a.is_minor() == b.is_minor() {
        return false;
    }
    let (minor, major) = if a.is_minor() { (a, b) } else { (b, a) };
    (minor.tonic() + 3) % 12 == major.tonic()
}

fn is_fifth(a: KeySignature, b: KeySignature) -> bool {
    if a.is_minor() != b.is_minor() {
        return false;
    }
    let d = (a.tonic() + 12 - b.tonic()) % 12;
    d == 7 || d == 5
}
