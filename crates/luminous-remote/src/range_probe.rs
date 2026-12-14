//! Transport-agnostic tag probing over HTTP Range requests (#2824).
//!
//! A remote library source reads a file's tags without downloading the audio:
//! the first 256 KB, extended across large ID3v2 tags or FLAC metadata blocks when
//! the tags don't fit. Each remote source (WebDAV, OneDrive) supplies only a
//! range-fetch callback; where each format keeps its tags is known here.

use anyhow::Result;

/// Fetches the inclusive byte range `start..=end` of one remote file.
pub type RangeFetch<'a> = dyn Fn(u64, u64) -> Result<Vec<u8>> + 'a;

/// Bytes fetched for the first probe of a file.
pub const HEAD_PROBE_SIZE: u64 = 256 * 1024;

/// Bytes fetched from the end of a file when the head leaves tags or duration unresolved.
pub const TAIL_PROBE_SIZE: u64 = 128 * 1024;

/// Fetches the head of a file and extends it across large tag blocks if needed.
/// Returns the buffer and whether it already holds every tag, so the caller can
/// skip a tail probe.
pub fn fetch_probe_head(fetch: &RangeFetch<'_>, content_length: u64) -> Result<(Vec<u8>, bool)> {
    let head_size = HEAD_PROBE_SIZE.min(content_length);
    let head_bytes = fetch(0, head_size.saturating_sub(1))?;
    Ok(extend_probe_head(fetch, head_bytes, content_length))
}

/// Fetches `[start, end)` of the file into `buf` at the same offsets (zero-extending
/// it), skipping whatever the head probe already holds. False if it came up short.
fn fill_probe_range(
    fetch: &RangeFetch<'_>,
    buf: &mut Vec<u8>,
    head_len: usize,
    start: usize,
    end: usize,
) -> bool {
    let from = start.max(head_len);
    if end <= from {
        return true;
    }
    match fetch(from as u64, (end - 1) as u64) {
        Ok(bytes) => {
            if buf.len() < from + bytes.len() {
                buf.resize(from + bytes.len(), 0);
            }
            buf[from..from + bytes.len()].copy_from_slice(&bytes);
            bytes.len() == end - from
        }
        Err(_) => false,
    }
}

/// Reads past the head probe when the tags don't fit in it: a FLAC with a large
/// padding or picture block, or an MP3 with a large ID3v2 tag (embedded art). The
/// head is cut mid-tag otherwise and the file's tags are lost. FLAC padding and
/// embedded pictures are skipped, not downloaded. Returns the (possibly longer)
/// buffer, plus whether it already holds every tag so the tail probe can be skipped.
pub fn extend_probe_head(
    fetch: &RangeFetch<'_>,
    mut buf: Vec<u8>,
    content_length: u64,
) -> (Vec<u8>, bool) {
    const MAX_METADATA_BYTES: usize = 16 * 1024 * 1024;
    const FLAC_BLOCK_PADDING: u8 = 1;
    const FLAC_BLOCK_PICTURE: u8 = 6;
    const FLAC_BLOCK_WINDOW: usize = 16 * 1024;
    let head_len = buf.len();
    if content_length as usize <= head_len {
        return (buf, false);
    }

    if buf.starts_with(b"ID3") && buf.len() >= 10 {
        let size = ((buf[6] as usize & 0x7f) << 21)
            | ((buf[7] as usize & 0x7f) << 14)
            | ((buf[8] as usize & 0x7f) << 7)
            | (buf[9] as usize & 0x7f);
        // The tag plus a little audio: the MPEG reader insists on finding a frame.
        let end = (size + 10 + 128 * 1024).min(content_length as usize);
        if end > head_len && size <= MAX_METADATA_BYTES {
            fill_probe_range(fetch, &mut buf, head_len, head_len, end);
        }
        return (buf, false);
    }

    if buf.starts_with(b"fLaC") {
        // `buf[..have]` is real data or a stand-in; the loop only reads past it.
        let mut have = head_len;
        let mut pos = 4usize;
        let mut fetched = 0usize;
        loop {
            if pos + 4 > have {
                // Read a window, not 4 bytes: it usually holds the block too, and
                // the next header, so a small block costs one request instead of two.
                let to = (pos + FLAC_BLOCK_WINDOW).min(content_length as usize);
                if to < pos + 4 || !fill_probe_range(fetch, &mut buf, have, pos, to) {
                    return (buf, false);
                }
                have = have.max(to);
            }
            let header = buf[pos];
            let is_last = header & 0x80 != 0;
            let block_type = header & 0x7f;
            let len = ((buf[pos + 1] as usize) << 16)
                | ((buf[pos + 2] as usize) << 8)
                | buf[pos + 3] as usize;
            let end = pos + 4 + len;
            if end > have {
                if block_type == FLAC_BLOCK_PADDING || block_type == FLAC_BLOCK_PICTURE {
                    // Padding is all zeros: stand in for it instead of downloading
                    // it. An embedded picture is skipped the same way, relabelled as
                    // padding so lofty steps over it: remote sync falls back to the
                    // folder image for art, so its bytes would only be downloaded to
                    // be thrown away.
                    if block_type == FLAC_BLOCK_PICTURE {
                        buf[pos] = (header & 0x80) | FLAC_BLOCK_PADDING;
                    }
                    if buf.len() < end {
                        buf.resize(end, 0);
                    }
                    have = end;
                } else {
                    fetched += len;
                    if fetched > MAX_METADATA_BYTES
                        || !fill_probe_range(fetch, &mut buf, have, pos + 4, end)
                    {
                        return (buf, false);
                    }
                    have = end;
                }
            }
            pos = end;
            if is_last {
                return (buf, true);
            }
        }
    }

    (buf, false)
}
