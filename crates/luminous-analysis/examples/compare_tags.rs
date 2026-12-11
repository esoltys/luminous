//! Compares tagged BPM and key values in a TSV (`id\tartist\talbum\ttitle\tbpm\tkey\tpath`)
//! against `luminous_analysis::analyze_musical_properties`.

use luminous_analysis::{analyze_musical_properties, decode_mono, KeySignature};
use luminous_audio::OfflineDecoder;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

fn main() {
    let tsv_path = std::env::args()
        .nth(1)
        .expect("usage: compare_tags <tagged_songs.tsv>");
    let file = File::open(&tsv_path).expect("open tsv");
    let reader = BufReader::new(file);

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

    println!("artist\talbum\ttitle\ttag_bpm\tdet_bpm\tbpm_status\ttag_key\tdet_key\tkey_status");

    for line in reader.lines() {
        let line = line.expect("read line");
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        let artist = parts[1];
        let album = parts[2];
        let title = parts[3];
        let tag_bpm: f32 = parts[4].parse().unwrap_or(0.0);
        let tag_key_raw = parts[5].trim();
        let path = Path::new(parts[6]);

        let decoder = match OfflineDecoder::open_file(path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("SKIP {artist} - {title}: {e}");
                continue;
            }
        };
        let (samples, sr) = decode_mono(decoder);
        let analysis = analyze_musical_properties(&samples, sr);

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

        let key_status = if !tag_key_raw.is_empty() {
            match KeySignature::parse(tag_key_raw) {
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
        let tag_key_disp = if tag_key_raw.is_empty() {
            "-"
        } else {
            tag_key_raw
        };

        println!(
            "{artist}\t{album}\t{title}\t{tag_bpm_str}\t{det_bpm_str}\t{bpm_status}\t{tag_key_disp}\t{det_key_str}\t{key_status}"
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
