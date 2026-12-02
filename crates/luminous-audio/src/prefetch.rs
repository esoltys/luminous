//! Chunked read-ahead and background prefetching for [`MediaSource`] readers.
//!
//! Symphonia's `MediaSourceStream` uses a small 64 KiB internal buffer and calls
//! `MediaSource::read()` synchronously on the decode thread. On high-latency or
//! jittery sources (HTTP/WebDAV streams, mapped network drives over SMB/CIFS),
//! small synchronous reads stall the decode thread and underrun the playback
//! ring buffer.
//!
//! [`ChunkedPrefetchReader`] wraps any [`ChunkSource`] (a [`FileChunkSource`]
//! for local/network files or an HTTP range backend) in a 1 MiB in-memory chunk
//! buffer and prefetches the next chunk on a background thread once reading
//! crosses the halfway mark of the current chunk.

use parking_lot::Mutex;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{mpsc, Arc};
use symphonia::core::io::MediaSource;

/// Default 1 MiB chunk size for buffered streaming and network-drive playback.
pub const DEFAULT_CHUNK_SIZE: usize = 1024 * 1024;

/// One fetched byte range returned by a [`ChunkSource`].
pub struct FetchedChunk {
    pub data: Vec<u8>,
    pub buffer_start: u64,
    pub total_length: Option<u64>,
}

/// Backend capable of fetching arbitrary byte ranges for [`ChunkedPrefetchReader`].
pub trait ChunkSource: Send + Sync + 'static {
    /// Fetches up to `len` bytes starting at `start`. Returning empty `data`
    /// signals EOF at `start`.
    fn fetch_chunk(&self, start: u64, len: usize) -> Result<FetchedChunk, String>;

    /// Optional fallback to discover total byte length when `SeekFrom::End` is
    /// called and the length is not yet known.
    fn discover_total_length(&self) -> Option<u64> {
        None
    }

    /// Optional human-readable label for error messages (never secret credentials).
    fn label(&self) -> &str {
        "media source"
    }
}

struct PrefetchWorker {
    expected_start: u64,
    rx: mpsc::Receiver<Result<FetchedChunk, String>>,
}

impl PrefetchWorker {
    fn contains(&self, pos: u64, chunk_size: usize) -> bool {
        pos >= self.expected_start && pos < self.expected_start + chunk_size as u64
    }
}

/// A seekable [`MediaSource`] that buffers 1 MiB chunks in memory and
/// prefetches the next chunk on a background thread ahead of the decoder.
pub struct ChunkedPrefetchReader<S: ChunkSource> {
    source: Arc<S>,
    total_length: u64,
    position: u64,
    buffer: Vec<u8>,
    buffer_start: u64,
    chunk_size: usize,
    prefetch: Mutex<Option<PrefetchWorker>>,
}

impl<S: ChunkSource> ChunkedPrefetchReader<S> {
    /// Opens a prefetching reader over `source` using `chunk_size` bytes per
    /// fetch and pre-loading the initial chunk at offset 0.
    pub fn open(source: S, chunk_size: usize, known_length: Option<u64>) -> Result<Self, String> {
        let mut reader = Self {
            source: Arc::new(source),
            total_length: known_length.unwrap_or(0),
            position: 0,
            buffer: Vec::new(),
            buffer_start: 0,
            chunk_size: chunk_size.max(1),
            prefetch: Mutex::new(None),
        };
        reader.fill_buffer(0)?;
        Ok(reader)
    }

    /// Sets or overrides the known total length in bytes.
    pub fn set_total_length(&mut self, length: u64) {
        self.total_length = length;
    }

    /// Returns the `expected_start` of any in-flight prefetch, for testing.
    #[doc(hidden)]
    pub fn prefetch_expected_start(&self) -> Option<u64> {
        self.prefetch.lock().as_ref().map(|w| w.expected_start)
    }

    /// Updates `chunk_size` and re-primes the buffer from offset 0, for testing.
    #[doc(hidden)]
    pub fn reprime_with_chunk_size(&mut self, chunk_size: usize) -> Result<(), String> {
        self.chunk_size = chunk_size.max(1);
        self.position = 0;
        self.fill_buffer(0)
    }

    fn fill_buffer(&mut self, start: u64) -> Result<(), String> {
        *self.prefetch.lock() = None;
        let chunk = self.source.fetch_chunk(start, self.chunk_size)?;
        self.apply_chunk(chunk);
        Ok(())
    }

    fn apply_chunk(&mut self, chunk: FetchedChunk) {
        if let Some(total) = chunk.total_length {
            if self.total_length == 0 {
                self.total_length = total;
            }
        }
        self.buffer_start = chunk.buffer_start;
        self.buffer = chunk.data;
    }

    fn in_buffer(&self, pos: u64) -> bool {
        pos >= self.buffer_start && pos < self.buffer_start + self.buffer.len() as u64
    }

    fn fill_buffer_or_take_prefetch(&mut self, pos: u64) -> Result<(), String> {
        let prefetched = {
            let mut guard = self.prefetch.lock();
            if let Some(worker) = guard.as_ref() {
                if worker.contains(pos, self.chunk_size) {
                    guard.take()
                } else {
                    *guard = None;
                    None
                }
            } else {
                None
            }
        };

        if let Some(worker) = prefetched {
            if let Ok(res) = worker.rx.recv() {
                let chunk = res?;
                self.apply_chunk(chunk);
                return Ok(());
            }
            // Prefetch worker disconnected prematurely; fall back to synchronous fetch.
        }

        self.fill_buffer(pos)
    }

    fn trigger_prefetch_if_needed(&self) {
        if self.buffer.is_empty() {
            return;
        }
        let halfway = self.buffer_start + (self.buffer.len() as u64 / 2);
        if self.position < halfway {
            return;
        }
        let next_start = self.buffer_start + self.buffer.len() as u64;
        if self.total_length > 0 && next_start >= self.total_length {
            return;
        }

        let mut guard = self.prefetch.lock();
        if guard.is_some() {
            return;
        }

        let source = Arc::clone(&self.source);
        let chunk_size = self.chunk_size;
        let (tx, rx) = mpsc::channel();
        let spawn_res = std::thread::Builder::new()
            .name("luminous-media-prefetch".to_string())
            .spawn(move || {
                let res = source.fetch_chunk(next_start, chunk_size);
                let _ = tx.send(res);
            });

        if spawn_res.is_ok() {
            *guard = Some(PrefetchWorker {
                expected_start: next_start,
                rx,
            });
        }
    }
}

impl<S: ChunkSource> Read for ChunkedPrefetchReader<S> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.total_length > 0 && self.position >= self.total_length {
            return Ok(0);
        }

        if !self.in_buffer(self.position) {
            self.fill_buffer_or_take_prefetch(self.position)
                .map_err(std::io::Error::other)?;

            if self.buffer.is_empty() {
                return Ok(0);
            }
            if self.position < self.buffer_start {
                return Err(std::io::Error::other(format!(
                    "Source returned an out-of-range byte offset for '{}'",
                    self.source.label()
                )));
            }
        }

        let offset_in_buffer = (self.position - self.buffer_start) as usize;
        let available = self.buffer.len().saturating_sub(offset_in_buffer);
        if available == 0 {
            return Ok(0);
        }

        let to_read = buf.len().min(available);
        buf[..to_read].copy_from_slice(&self.buffer[offset_in_buffer..offset_in_buffer + to_read]);
        self.position += to_read as u64;
        self.trigger_prefetch_if_needed();
        Ok(to_read)
    }
}

impl<S: ChunkSource> Seek for ChunkedPrefetchReader<S> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        let new_pos = match pos {
            SeekFrom::Start(offset) => offset as i64,
            SeekFrom::Current(offset) => self.position as i64 + offset,
            SeekFrom::End(offset) => {
                if self.total_length == 0 {
                    if let Some(len) = self.source.discover_total_length() {
                        self.total_length = len;
                    }
                }
                if self.total_length > 0 {
                    self.total_length as i64 + offset
                } else {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "Cannot seek from end of stream with unknown length",
                    ));
                }
            }
        };

        if new_pos < 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Cannot seek to a negative position",
            ));
        }

        self.position = new_pos as u64;

        let in_prefetch_range = {
            let guard = self.prefetch.lock();
            guard
                .as_ref()
                .is_some_and(|w| w.contains(self.position, self.chunk_size))
        };
        if !self.in_buffer(self.position) && !in_prefetch_range {
            *self.prefetch.lock() = None;
        }

        Ok(self.position)
    }
}

impl<S: ChunkSource> MediaSource for ChunkedPrefetchReader<S> {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        if self.total_length > 0 {
            Some(self.total_length)
        } else {
            None
        }
    }
}

/// [`ChunkSource`] backed by a [`std::fs::File`] for local and mapped network
/// drives.
pub struct FileChunkSource {
    // Guarded by a Mutex so background prefetching and synchronous seeks never
    // race on the OS file cursor.
    file: Mutex<std::fs::File>,
    label: String,
    length: u64,
}

impl FileChunkSource {
    /// Wraps an already-opened [`std::fs::File`] with a display `label` for
    /// error messages.
    pub fn new(file: std::fs::File, label: impl Into<String>) -> Self {
        let length = file.metadata().map(|m| m.len()).unwrap_or(0);
        Self {
            file: Mutex::new(file),
            label: label.into(),
            length,
        }
    }

    /// Returns the file's byte length from metadata, if non-zero.
    pub fn known_length(&self) -> Option<u64> {
        (self.length > 0).then_some(self.length)
    }
}

impl ChunkSource for FileChunkSource {
    fn fetch_chunk(&self, start: u64, len: usize) -> Result<FetchedChunk, String> {
        if self.length > 0 && start >= self.length {
            return Ok(FetchedChunk {
                data: Vec::new(),
                buffer_start: start,
                total_length: Some(self.length),
            });
        }

        let to_read = if self.length > 0 {
            (len as u64).min(self.length - start) as usize
        } else {
            len
        };

        let mut file = self.file.lock();
        file.seek(SeekFrom::Start(start))
            .map_err(|e| format!("Cannot seek '{}': {e}", self.label))?;

        let mut data = vec![0u8; to_read];
        let mut read_total = 0;
        while read_total < to_read {
            match file.read(&mut data[read_total..]) {
                Ok(0) => break,
                Ok(n) => read_total += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("Cannot read '{}': {e}", self.label)),
            }
        }
        data.truncate(read_total);

        Ok(FetchedChunk {
            data,
            buffer_start: start,
            total_length: self.known_length(),
        })
    }

    fn label(&self) -> &str {
        &self.label
    }
}

/// Opens `path` as a 1 MiB chunked-prefetching [`MediaSource`].
pub fn open_prefetch_file(path: &str) -> Result<ChunkedPrefetchReader<FileChunkSource>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Cannot open file '{path}': {e}"))?;
    let source = FileChunkSource::new(file, path);
    let known_length = source.known_length();
    ChunkedPrefetchReader::open(source, DEFAULT_CHUNK_SIZE, known_length)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    struct SlowMockSource {
        data: Vec<u8>,
        fetches: Arc<AtomicUsize>,
        delay: Duration,
    }

    impl ChunkSource for SlowMockSource {
        fn fetch_chunk(&self, start: u64, len: usize) -> Result<FetchedChunk, String> {
            self.fetches.fetch_add(1, Ordering::SeqCst);
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            let start_idx = start as usize;
            if start_idx >= self.data.len() {
                return Ok(FetchedChunk {
                    data: Vec::new(),
                    buffer_start: start,
                    total_length: Some(self.data.len() as u64),
                });
            }
            let end_idx = (start_idx + len).min(self.data.len());
            Ok(FetchedChunk {
                data: self.data[start_idx..end_idx].to_vec(),
                buffer_start: start,
                total_length: Some(self.data.len() as u64),
            })
        }
    }

    #[test]
    fn sequential_read_triggers_background_prefetch_and_serves_all_bytes() {
        let payload: Vec<u8> = (0u8..=255).cycle().take(48).collect();
        let fetches = Arc::new(AtomicUsize::new(0));
        let source = SlowMockSource {
            data: payload.clone(),
            fetches: Arc::clone(&fetches),
            delay: Duration::from_millis(5),
        };

        let mut reader =
            ChunkedPrefetchReader::open(source, 16, Some(payload.len() as u64)).unwrap();
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
        assert_eq!(reader.prefetch_expected_start(), None);

        // Read 9 bytes -> crosses halfway mark (8) of 16-byte chunk and triggers prefetch for 16..32
        let mut head = [0u8; 9];
        reader.read_exact(&mut head).unwrap();
        assert_eq!(&head, &payload[..9]);
        assert_eq!(reader.prefetch_expected_start(), Some(16));

        // Read the rest of the payload and verify exact match
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).unwrap();
        assert_eq!(&rest, &payload[9..]);
    }

    #[test]
    fn seek_forward_and_backward_preserves_or_invalidates_prefetch() {
        let payload: Vec<u8> = (0u8..=255).cycle().take(64).collect();
        let source = SlowMockSource {
            data: payload.clone(),
            fetches: Arc::new(AtomicUsize::new(0)),
            delay: Duration::ZERO,
        };
        let mut reader =
            ChunkedPrefetchReader::open(source, 16, Some(payload.len() as u64)).unwrap();

        // Trigger prefetch for chunk 16..32
        let mut buf = [0u8; 9];
        reader.read_exact(&mut buf).unwrap();
        assert_eq!(reader.prefetch_expected_start(), Some(16));

        // Seek into the prefetched chunk preserves it
        assert_eq!(reader.seek(SeekFrom::Start(20)).unwrap(), 20);
        assert_eq!(reader.prefetch_expected_start(), Some(16));
        let mut b = [0u8; 4];
        reader.read_exact(&mut b).unwrap();
        assert_eq!(&b, &payload[20..24]);

        // Distant seek invalidates any in-flight prefetch and reads accurately
        assert_eq!(reader.seek(SeekFrom::Start(50)).unwrap(), 50);
        let mut tail = [0u8; 6];
        reader.read_exact(&mut tail).unwrap();
        assert_eq!(&tail, &payload[50..56]);

        // Seek from end works when total_length is known
        assert_eq!(reader.seek(SeekFrom::End(-4)).unwrap(), 60);
        let mut end = [0u8; 4];
        reader.read_exact(&mut end).unwrap();
        assert_eq!(&end, &payload[60..64]);
    }

    #[test]
    fn file_chunk_source_reads_across_chunks_and_handles_empty_file() {
        let dir = std::env::temp_dir().join(format!(
            "luminous-prefetch-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();

        // Empty file
        let empty_path = dir.join("empty.bin");
        std::fs::write(&empty_path, b"").unwrap();
        let mut empty_reader = open_prefetch_file(empty_path.to_str().unwrap()).unwrap();
        let mut buf = [0u8; 8];
        assert_eq!(empty_reader.read(&mut buf).unwrap(), 0);
        assert_eq!(empty_reader.byte_len(), None);

        // Multi-chunk file using small chunk size
        let data_path = dir.join("data.bin");
        let payload: Vec<u8> = (0u8..=250).cycle().take(100).collect();
        std::fs::write(&data_path, &payload).unwrap();

        let file = std::fs::File::open(&data_path).unwrap();
        let source = FileChunkSource::new(file, data_path.to_string_lossy());
        let len = source.known_length();
        let mut reader = ChunkedPrefetchReader::open(source, 24, len).unwrap();
        assert_eq!(reader.byte_len(), Some(100));

        let mut out = Vec::new();
        reader.read_to_end(&mut out).unwrap();
        assert_eq!(out, payload);

        drop(empty_reader);
        drop(reader);
        let _ = std::fs::remove_file(&empty_path);
        let _ = std::fs::remove_file(&data_path);
        let _ = std::fs::remove_dir(&dir);
    }
}
