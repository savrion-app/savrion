//! A file with one JSON value per line that only grows.

use anyhow::{Context, Result};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub struct Lines {
    file: File,
    /// Everything before this is whole lines.
    pub len: u64,
}

impl Lines {
    /// A temporary reader for rebuilding the index. Only the normal writer repairs a torn tail.
    pub fn complete(path: &Path) -> Result<Option<Lines>> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let len = file.metadata()?.len();
        let mut lines = Lines { file, len };
        if len != 0 && lines.read(len - 1, len)? != b"\n" {
            return Ok(None);
        }
        Ok(Some(lines))
    }

    /// Opens or makes the file. A line that was cut off by a crash is taken away: `append` never returned for it.
    pub fn open(path: &Path) -> Result<Lines> {
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path);
        let file = file.with_context(|| format!("can't open {}", path.display()))?;
        let len = file.metadata()?.len();
        let mut lines = Lines { file, len };
        let end = lines.last_line_end()?;
        if end < len {
            let tail = lines.read(end, len)?;
            lines.file.seek(SeekFrom::Start(len))?;
            if serde_json::from_slice::<serde_json::Value>(&tail).is_ok_and(|v| v.is_object()) {
                // Only the line end is missing.
                lines.file.write_all(b"\n")?;
                lines.len = len + 1;
            } else {
                lines.file.set_len(end)?;
                lines.len = end;
            }
            lines.file.sync_data()?;
        }
        Ok(lines)
    }

    fn last_line_end(&mut self) -> Result<u64> {
        let mut end = self.len;
        while end > 0 {
            let from = end.saturating_sub(64 * 1024);
            let block = self.read(from, end)?;
            if let Some(i) = block.iter().rposition(|b| *b == b'\n') {
                return Ok(from + i as u64 + 1);
            }
            end = from;
        }
        Ok(0)
    }

    /// Adds one line. After an error the file is as it was, or the next `open` makes it so.
    pub fn append(&mut self, mut line: Vec<u8>, flush: bool) -> Result<()> {
        line.push(b'\n');
        let r = (|| {
            self.file.seek(SeekFrom::Start(self.len))?;
            self.file.write_all(&line)?;
            if flush {
                self.file.sync_data()?;
            }
            Ok(())
        })();
        match r {
            Ok(()) => self.len += line.len() as u64,
            Err(_) => drop(self.file.set_len(self.len)),
        }
        r
    }

    pub fn read(&mut self, from: u64, to: u64) -> Result<Vec<u8>> {
        let mut bytes = vec![0; usize::try_from(to - from)?];
        self.file.seek(SeekFrom::Start(from))?;
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// Calls `each` with the place and the bytes of every line from `from` on.
    pub fn scan(&mut self, from: u64, mut each: impl FnMut(u64, &[u8]) -> Result<()>) -> Result<()> {
        self.file.seek(SeekFrom::Start(from))?;
        let mut pos = from;
        // Most chats are much smaller than the maximum scan buffer.
        let remaining = self.len - from;
        let capacity = remaining.clamp(1, 1 << 20) as usize;
        let mut reader = BufReader::with_capacity(capacity, &self.file).take(remaining);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? > 0 {
            each(pos, &line)?;
            pos += line.len() as u64;
            line.clear();
        }
        Ok(())
    }
}
