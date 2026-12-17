//! Compares tagged BPM and key values in a TSV (`id\tartist\talbum\ttitle\tbpm\tkey\tpath`)
//! against `luminous_analysis::analyze_musical_properties`.
//!
//! `compare_tags <tagged_songs.tsv> [--cache <dir>] [--threads <n>]`. With `--cache`, each
//! track's decoded mono PCM is kept in `<dir>/<id>.pcm` (sample rate as a little-endian `u32`,
//! then `f32` samples), so repeat runs skip decoding (the dataset lives on a network share).
//! `--shift <semitones>` analyses each track as if played that many semitones sharper (and so
//! `2^(n/12)` times faster): the detected key should rotate by `n` and the tempo scale by the same
//! factor, a check that needs no reference labels.
//! Tracks are analysed in parallel (`--threads 1` for stable timings); the summary reports the
//! total analysis time.

use luminous_analysis::{analyze_musical_properties, decode_mono, KeySignature, MusicalAnalysis};
use luminous_audio::OfflineDecoder;
use std::collections::HashMap;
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
    let mut shift = 0.0f32;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--cache" => cache = Some(PathBuf::from(args.next().expect("--cache <dir>"))),
            "--threads" => {
                threads = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .expect("--threads <n>")
            }
            "--shift" => {
                shift = args
                    .next()
                    .and_then(|n| n.parse().ok())
                    .expect("--shift <n>")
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
                let analysis = analyze_musical_properties(
                    &samples,
                    (sr as f32 * (shift / 12.0).exp2()).round() as u32,
                );
                *results[i].lock().unwrap() = Some((analysis, started.elapsed()));
            });
        }
    });

    let mut bpm_counts = Counts::default();
    let mut key_counts = Counts::default();
    let mut key_unparsed = 0usize;
    let mut analysed = 0usize;
    let mut analysis_time = Duration::ZERO;

    println!("artist\talbum\ttitle\ttag_bpm\tdet_bpm\tbpm_status\ttag_key\tdet_key\tkey_status");

    for (row, result) in rows.iter().zip(results) {
        let Some((analysis, elapsed)) = result.into_inner().unwrap() else {
            continue;
        };
        analysed += 1;
        analysis_time += elapsed;

        let bpm_status = if row.tag_bpm > 0.0 {
            let (category, label) = bpm_verdict(row.tag_bpm, analysis.bpm);
            bpm_counts.add(category);
            label
        } else {
            "-".to_string()
        };
        let key_status = match (row.tag_key.is_empty(), KeySignature::parse(&row.tag_key)) {
            (true, _) => "-",
            (false, None) => {
                key_unparsed += 1;
                "UNPARSED_TAG"
            }
            (false, Some(tag)) => {
                let (category, label) = key_verdict(tag, analysis.key);
                key_counts.add(category);
                label
            }
        };

        let or_dash = |s: Option<String>| s.unwrap_or_else(|| "-".to_string());
        let or_none = |s: Option<String>| s.unwrap_or_else(|| "NONE".to_string());
        println!(
            "{}\t{}\t{}\t{}\t{}\t{bpm_status}\t{}\t{}\t{key_status}",
            row.artist,
            row.album,
            row.title,
            or_dash((row.tag_bpm > 0.0).then(|| format!("{:.1}", row.tag_bpm))),
            or_none(analysis.bpm.map(|b| format!("{b:.1}"))),
            or_dash((!row.tag_key.is_empty()).then(|| row.tag_key.clone())),
            or_none(analysis.key.map(|k| k.standard())),
        );
    }

    eprintln!("\n=== SUMMARY ===");
    eprintln!(
        "BPM (n={}): {}",
        bpm_counts.total,
        bpm_counts.summary(&["exact<=1", "close<=2%", "half/double", "none", "other_miss"])
    );
    eprintln!(
        "KEY (n={}, unparsed={key_unparsed}): {}",
        key_counts.total,
        key_counts.summary(&[
            "exact",
            "relative",
            "parallel",
            "fifth",
            "none",
            "other_miss"
        ])
    );
    // Wall time per track, summed: only comparable between runs made with `--threads 1`, since
    // parallel runs contend for cores and memory bandwidth.
    eprintln!(
        "TIME: {analysed} tracks, analysis {:.2} s summed wall time, {:.1} ms/track",
        analysis_time.as_secs_f64(),
        analysis_time.as_secs_f64() * 1000.0 / analysed.max(1) as f64
    );
}

/// How many compared tracks fell into each summary category.
#[derive(Default)]
struct Counts {
    total: usize,
    by_category: HashMap<&'static str, usize>,
}

impl Counts {
    fn add(&mut self, category: &'static str) {
        self.total += 1;
        *self.by_category.entry(category).or_default() += 1;
    }

    /// `category: count` for each of `order`, comma-separated.
    fn summary(&self, order: &[&str]) -> String {
        order
            .iter()
            .map(|c| format!("{c}: {}", self.by_category.get(c).copied().unwrap_or(0)))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Compares a detected tempo with the tagged one: (summary category, TSV status).
fn bpm_verdict(tag: f32, detected: Option<f32>) -> (&'static str, String) {
    let Some(det) = detected else {
        return ("none", "NONE".to_string());
    };
    let within_2pct = |bpm: f32| (bpm - tag).abs() / tag <= 0.02;
    if (det - tag).abs() <= 1.0 {
        ("exact<=1", "EXACT(<=1)".to_string())
    } else if within_2pct(det) {
        ("close<=2%", "CLOSE(<=2%)".to_string())
    } else if within_2pct(det * 2.0) {
        ("half/double", "HALF_TEMPO".to_string())
    } else if within_2pct(det * 0.5) {
        ("half/double", "DOUBLE_TEMPO".to_string())
    } else {
        ("other_miss", format!("MISS({:+.1})", det - tag))
    }
}

/// Compares a detected key with the tagged one: (summary category, TSV status).
fn key_verdict(tag: KeySignature, detected: Option<KeySignature>) -> (&'static str, &'static str) {
    match detected {
        None => ("none", "NONE"),
        Some(det) if det == tag => ("exact", "EXACT"),
        Some(det) if is_relative(tag, det) => ("relative", "RELATIVE"),
        Some(det) if det.tonic() == tag.tonic() => ("parallel", "PARALLEL"),
        Some(det) if is_fifth(tag, det) => ("fifth", "FIFTH"),
        Some(_) => ("other_miss", "MISS"),
    }
}

/// Decoded mono PCM for `row`, read from (or written to) the cache when one is given.
fn load_pcm(row: &Row, cache: Option<&Path>) -> Option<(Vec<f32>, u32)> {
    let cached = cache.map(|dir| dir.join(format!("{}.pcm", row.id)));
    if let Some(bytes) = cached.as_ref().and_then(|p| fs::read(p).ok()) {
        // A file too short to hold the sample rate is treated as a miss and decoded again.
        if let Some((sr, rest)) = bytes.split_first_chunk::<4>() {
            let (chunks, _) = rest.as_chunks::<4>();
            let samples = chunks.iter().map(|&b| f32::from_le_bytes(b)).collect();
            return Some((samples, u32::from_le_bytes(*sr)));
        }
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
