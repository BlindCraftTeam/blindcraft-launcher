//! A file on a web server read in pieces (HTTP range requests), so the catalog builder can read
//! one small file out of a large zip file (an add-on's `manifest.ini`) without downloading all of
//! it. Pieces are fetched in blocks of [`BLOCK`] bytes and kept, so the zip reader's small reads
//! cost one request per block.

use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom};

/// Bytes fetched at a time.
pub const BLOCK: u64 = 128 * 1024;
/// The most blocks one file may fetch (8 MB), so a strange file can't download everything.
pub const MAX_BLOCKS: usize = 64;

/// A file of `size` bytes whose bytes `start..=end` come from `fetch(start, end)`.
pub struct RangeFile<F> {
    size: u64,
    pos: u64,
    fetch: F,
    blocks: BTreeMap<u64, Vec<u8>>,
}

impl<F: FnMut(u64, u64) -> Result<Vec<u8>, String>> RangeFile<F> {
    pub fn new(size: u64, fetch: F) -> Self {
        Self { size, pos: 0, fetch, blocks: BTreeMap::new() }
    }

    /// How many blocks were fetched.
    pub fn fetched(&self) -> usize {
        self.blocks.len()
    }

    fn block(&mut self, index: u64) -> io::Result<&[u8]> {
        if !self.blocks.contains_key(&index) {
            if self.blocks.len() >= MAX_BLOCKS {
                return Err(io::Error::other(format!("more than {MAX_BLOCKS} pieces of the file were needed")));
            }
            let start = index * BLOCK;
            let end = (start + BLOCK).min(self.size) - 1;
            let bytes = (self.fetch)(start, end).map_err(io::Error::other)?;
            if bytes.len() as u64 != end - start + 1 {
                return Err(io::Error::other(format!("asked for {} bytes at {start}, got {}", end - start + 1, bytes.len())));
            }
            self.blocks.insert(index, bytes);
        }
        Ok(&self.blocks[&index])
    }
}

impl<F: FnMut(u64, u64) -> Result<Vec<u8>, String>> Read for RangeFile<F> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        let index = self.pos / BLOCK;
        let offset = (self.pos % BLOCK) as usize;
        let block = self.block(index)?;
        let n = (block.len() - offset).min(buf.len());
        buf[..n].copy_from_slice(&block[offset..offset + n]);
        self.pos += n as u64;
        Ok(n)
    }
}

impl<F> Seek for RangeFile<F> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.size.checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = pos.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start of the file"))?;
        Ok(self.pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with_big_file() -> Vec<u8> {
        let mut out = io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("voice.bin", stored).unwrap();
        // 3 MB that doesn't compress, before the manifest.
        let mut x: u32 = 1;
        let big: Vec<u8> = (0..3_000_000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        zip.write_all(&big).unwrap();
        zip.start_file("manifest.ini", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"name = voice\nsummary = A voice\nversion = 1.0\n").unwrap();
        zip.finish().unwrap();
        out.into_inner()
    }

    #[test]
    fn reads_one_file_from_a_zip_in_a_few_pieces() {
        let data = zip_with_big_file();
        let mut asked = 0u64;
        let file = RangeFile::new(data.len() as u64, |start, end| {
            asked += end - start + 1;
            Ok(data[start as usize..=end as usize].to_vec())
        });
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut text = String::new();
        archive.by_name("manifest.ini").unwrap().read_to_string(&mut text).unwrap();
        assert!(text.contains("summary = A voice"));
        drop(archive);
        assert!(asked <= 3 * BLOCK, "read {asked} bytes of {}", data.len());
    }

    #[test]
    fn a_short_answer_is_an_error() {
        let mut file = RangeFile::new(1000, |_, _| Ok(vec![0; 10]));
        let mut buf = [0u8; 4];
        assert!(file.read(&mut buf).is_err());
    }

    #[test]
    fn stops_after_too_many_pieces() {
        let size = BLOCK * (MAX_BLOCKS as u64 + 2);
        let mut file = RangeFile::new(size, |s, e| Ok(vec![0; (e - s + 1) as usize]));
        let mut all = Vec::new();
        assert!(file.read_to_end(&mut all).is_err());
        assert_eq!(file.fetched(), MAX_BLOCKS);
    }
}
