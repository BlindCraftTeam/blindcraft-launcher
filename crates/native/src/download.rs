//! Downloading a release file: into the downloads folder as `<name>.part`, hashed while it
//! arrives, checked against GitHub's SHA-256, then renamed. Any failure removes the part file.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use blindcraft_core::release::{human_size, Asset};
use sha2::{Digest, Sha256};

use crate::http::{Client, STALL_TIMEOUT};
use crate::log;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    /// GitHub publishes no SHA-256 for the file, so it can't be checked.
    NoChecksum,
    /// The file that arrived isn't the one GitHub published.
    ChecksumMismatch { expected: String, got: String },
    /// Fewer or more bytes arrived than GitHub said.
    WrongSize { expected: u64, got: u64 },
    /// No bytes arrived for [`STALL_TIMEOUT`].
    Stalled,
    Cancelled,
    /// Paused: the part already downloaded is kept, and a later download continues from it.
    Paused { done: u64, total: u64 },
    Network(String),
    Disk(String),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoChecksum => write!(f, "GitHub publishes no SHA-256 checksum for this file, so it can't be checked and was not installed."),
            Self::ChecksumMismatch { .. } => write!(f, "The downloaded file did not match its SHA-256 checksum, so it was not installed. Try again."),
            Self::WrongSize { expected, got } => write!(f, "The download stopped early ({} of {}). Try again.", human_size(*got), human_size(*expected)),
            Self::Stalled => write!(f, "The download stopped: nothing arrived for {} seconds. Check the internet connection and try again.", STALL_TIMEOUT.as_secs()),
            Self::Cancelled => write!(f, "The download was cancelled."),
            Self::Paused { done, total } => write!(f, "The download is paused at {} of {}.", human_size(*done), human_size(*total)),
            Self::Network(e) => write!(f, "The download failed ({e}). Check the internet connection and try again."),
            Self::Disk(e) => write!(f, "The download could not be saved ({e}). Check the free space and try again."),
        }
    }
}

impl std::error::Error for DownloadError {}

/// Removes the part file unless the download finished.
struct PartFile {
    path: PathBuf,
    keep: bool,
}

impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.keep {
            match fs::remove_file(&self.path) {
                Ok(()) => log::line(format!("download: removed {}", self.path.display())),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => log::line(format!("download: could not remove {}: {e}", self.path.display())),
            }
        }
    }
}

/// Downloads `asset` into `dir` and returns the finished file. `progress(done, total)` is called
/// as bytes arrive; setting `cancel` stops it.
pub fn download(
    client: &Client,
    asset: &Asset,
    dir: &Path,
    cancel: &AtomicBool,
    progress: impl FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    download_resumable(client, asset, dir, cancel, &AtomicBool::new(false), progress)
}

/// As [`download`], and setting `pause` stops it keeping the part already downloaded. A part
/// left from before is continued (an HTTP range request) when the server allows it.
pub fn download_resumable(
    client: &Client,
    asset: &Asset,
    dir: &Path,
    cancel: &AtomicBool,
    pause: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, DownloadError> {
    let expected = asset.sha256.clone().ok_or(DownloadError::NoChecksum)?;
    fs::create_dir_all(dir).map_err(|e| DownloadError::Disk(e.to_string()))?;
    let name = Path::new(&asset.name).file_name().map(|n| n.to_owned()).ok_or_else(|| DownloadError::Disk("bad file name".into()))?;
    let done_path = dir.join(&name);
    let mut part = PartFile { path: dir.join(format!("{}.part", name.to_string_lossy())), keep: false };

    // What's already here from a paused download, hashed again so the check covers all of it.
    let mut hasher = Sha256::new();
    let mut have: u64 = 0;
    if let Ok(meta) = fs::metadata(&part.path)
        && meta.len() > 0
        && (asset.size == 0 || meta.len() < asset.size)
        && let Ok(mut existing) = File::open(&part.path)
    {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match existing.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    hasher.update(&buf[..n]);
                    have += n as u64;
                }
                Err(_) => {
                    hasher = Sha256::new();
                    have = 0;
                    break;
                }
            }
        }
    }

    log::line(format!("download: GET {} ({}){}", asset.download_url, human_size(asset.size), if have > 0 { format!(", continuing from {}", human_size(have)) } else { String::new() }));
    let started = Instant::now();
    let mut request = client.files_agent().get(&asset.download_url);
    if have > 0 {
        request = request.set("Range", &format!("bytes={have}-"));
    }
    let response = request.call().map_err(|e| match e {
        ureq::Error::Status(code, _) => DownloadError::Network(format!("error {code}")),
        ureq::Error::Transport(t) => DownloadError::Network(t.to_string()),
    })?;
    let resumed = have > 0 && response.status() == 206;
    if have > 0 && !resumed {
        log::line("download: the server sent the whole file; starting over");
        hasher = Sha256::new();
        have = 0;
    }
    let length: Option<u64> = response.header("content-length").and_then(|l| l.parse().ok());
    let total = length.map(|l| l + have).unwrap_or(asset.size);
    let mut reader = response.into_reader();
    let file = if resumed {
        fs::OpenOptions::new().append(true).open(&part.path)
    } else {
        File::create(&part.path)
    }
    .map_err(|e| DownloadError::Disk(e.to_string()))?;
    let mut writer = BufWriter::new(file);
    let mut buf = vec![0u8; 64 * 1024];
    let mut done: u64 = have;
    let mut last_logged_quarter = if total > 0 { (done * 4 / total).min(4) } else { 0 };
    progress(done, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            log::line("download: cancelled");
            return Err(DownloadError::Cancelled);
        }
        if pause.load(Ordering::Relaxed) {
            let _ = writer.flush();
            part.keep = true;
            log::line(format!("download: paused at {done} bytes"));
            return Err(DownloadError::Paused { done, total });
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {
                log::line(format!("download: stalled after {done} bytes"));
                return Err(DownloadError::Stalled);
            }
            Err(e) => {
                log::line(format!("download: failed after {done} bytes: {e}"));
                return Err(DownloadError::Network(e.to_string()));
            }
        };
        hasher.update(&buf[..n]);
        writer.write_all(&buf[..n]).map_err(|e| DownloadError::Disk(e.to_string()))?;
        done += n as u64;
        progress(done, total);
        if total > 0 {
            let quarter = (done * 4 / total).min(4);
            if quarter > last_logged_quarter {
                last_logged_quarter = quarter;
                log::line(format!("download: {}% ({})", quarter * 25, human_size(done)));
            }
        }
    }
    writer.flush().map_err(|e| DownloadError::Disk(e.to_string()))?;
    drop(writer);

    if asset.size > 0 && done != asset.size {
        log::line(format!("download: wrong size, {done} of {}", asset.size));
        return Err(DownloadError::WrongSize { expected: asset.size, got: done });
    }
    let got = crate::util::hex(&hasher.finalize());
    if !got.eq_ignore_ascii_case(&expected) {
        log::line(format!("download: SHA-256 mismatch: expected {expected}, got {got}"));
        return Err(DownloadError::ChecksumMismatch { expected, got });
    }
    fs::rename(&part.path, &done_path).map_err(|e| DownloadError::Disk(e.to_string()))?;
    part.keep = true;
    log::line(format!("download: done in {:.1} s, SHA-256 matches: {}", started.elapsed().as_secs_f32(), done_path.display()));
    Ok(done_path)
}

/// Removes finished downloads older than a day and unfinished parts older than a week.
pub fn clean_downloads(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > 24 * 3600);
        // Unfinished parts are kept a week, so a paused download can continue.
        let part = path.extension().is_some_and(|e| e == "part");
        let stale_part = part
            && entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 7 * 24 * 3600);
        if stale_part || (old && !part) {
            if fs::remove_file(&path).is_ok() {
                log::line(format!("download: cleaned up {}", path.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// Serves `body` once on a local port and returns its address.
    fn serve_once(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        format!("http://{addr}/file.bin")
    }

    /// Serves `body` once, honouring a `Range: bytes=N-` request with a 206 and the rest.
    fn serve_range_once(body: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let mut from = 0usize;
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        from = v.trim().trim_end_matches('-').parse().unwrap_or(0);
                    }
                    line.clear();
                }
                let rest = &body[from..];
                let head = if from > 0 {
                    format!("HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\nConnection: close\r\n\r\n", rest.len(), body.len() - 1, body.len())
                } else {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", rest.len())
                };
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(rest);
            }
        });
        format!("http://{addr}/file.bin")
    }

    #[test]
    fn a_paused_part_continues_with_a_range_request() {
        let dir = temp_dir("range");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("file.bin.part"), &BODY[..7]).unwrap();
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_range_once(BODY), Some(crate::util::sha256_hex(BODY)));
        let mut first = None;
        let path = download_resumable(&client, &a, &dir, &AtomicBool::new(false), &AtomicBool::new(false), |d, _| {
            first.get_or_insert(d);
        })
        .unwrap();
        assert_eq!(first, Some(7), "progress starts from the part already here");
        assert_eq!(fs::read(&path).unwrap(), BODY);
        fs::remove_dir_all(&dir).unwrap();
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bcl-download-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    const BODY: &[u8] = b"BlindCraft test file";

    fn asset(url: String, sha256: Option<String>) -> Asset {
        Asset { name: "file.bin".into(), size: BODY.len() as u64, download_url: url, sha256 }
    }

    #[test]
    fn good_checksum_keeps_the_file() {
        let dir = temp_dir("good");
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_once(BODY), Some(crate::util::sha256_hex(BODY)));
        let mut last = (0, 0);
        let path = download(&client, &a, &dir, &AtomicBool::new(false), |d, t| last = (d, t)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), BODY);
        assert_eq!(last, (BODY.len() as u64, BODY.len() as u64));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn wrong_checksum_is_refused_and_leaves_nothing() {
        let dir = temp_dir("bad");
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_once(BODY), Some("0".repeat(64)));
        let err = download(&client, &a, &dir, &AtomicBool::new(false), |_, _| {}).unwrap_err();
        assert!(matches!(err, DownloadError::ChecksumMismatch { .. }));
        assert!(!dir.join("file.bin").exists());
        assert!(!dir.join("file.bin.part").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_checksum_is_refused_before_downloading() {
        let dir = temp_dir("none");
        let client = Client::new(dir.join("cache"));
        let a = asset("http://127.0.0.1:9/never".into(), None);
        assert_eq!(download(&client, &a, &dir, &AtomicBool::new(false), |_, _| {}).unwrap_err(), DownloadError::NoChecksum);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_paused_part_is_kept_and_continued() {
        let dir = temp_dir("resume");
        fs::create_dir_all(&dir).unwrap();
        // Half the file from an earlier, paused download; this server ignores ranges and sends it
        // all, so the download starts over and still checks out.
        fs::write(dir.join("file.bin.part"), &BODY[..5]).unwrap();
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_once(BODY), Some(crate::util::sha256_hex(BODY)));
        let path = download_resumable(&client, &a, &dir, &AtomicBool::new(false), &AtomicBool::new(false), |_, _| {}).unwrap();
        assert_eq!(fs::read(&path).unwrap(), BODY);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn pause_keeps_the_part() {
        let dir = temp_dir("pause");
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_once(BODY), Some(crate::util::sha256_hex(BODY)));
        let err = download_resumable(&client, &a, &dir, &AtomicBool::new(false), &AtomicBool::new(true), |_, _| {}).unwrap_err();
        assert!(matches!(err, DownloadError::Paused { .. }));
        assert!(dir.join("file.bin.part").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cancel_stops_and_leaves_nothing() {
        let dir = temp_dir("cancel");
        let client = Client::new(dir.join("cache"));
        let a = asset(serve_once(BODY), Some(crate::util::sha256_hex(BODY)));
        let err = download(&client, &a, &dir, &AtomicBool::new(true), |_, _| {}).unwrap_err();
        assert_eq!(err, DownloadError::Cancelled);
        assert!(!dir.join("file.bin.part").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
