//! Gives the Parquet library the parts of a file that it asks for. Its own way needs a second handle for the same file, which
//! a program in WebAssembly can't have.

use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::sync::Arc;

use bytes::Bytes;
use parquet::errors::{ParquetError, Result};
use parquet::file::reader::{ChunkReader, Length};

/// Parts are read into memory at once, so a broken file must not ask for more than there is.
pub struct FileParts {
    file: Arc<File>,
    length: u64,
}

impl FileParts {
    pub fn open(path: &str) -> io::Result<FileParts> {
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        Ok(FileParts { file: Arc::new(file), length })
    }
}

impl Length for FileParts {
    fn len(&self) -> u64 {
        self.length
    }
}

impl ChunkReader for FileParts {
    type T = BufReader<Part>;

    fn get_read(&self, start: u64) -> Result<BufReader<Part>> {
        Ok(BufReader::new(Part { file: self.file.clone(), at: start }))
    }

    fn get_bytes(&self, start: u64, length: usize) -> Result<Bytes> {
        if start.checked_add(length as u64).is_none_or(|end| end > self.length) {
            return Err(ParquetError::EOF("a part is outside of the file".into()));
        }
        let mut bytes = vec![0; length];
        Part { file: self.file.clone(), at: start }.read_exact(&mut bytes)?;
        Ok(bytes.into())
    }
}

/// The rest of the file from one place on. Others can read elsewhere meanwhile.
pub struct Part {
    file: Arc<File>,
    at: u64,
}

impl Read for Part {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut file = &*self.file;
        file.seek(SeekFrom::Start(self.at))?;
        let count = file.read(buffer)?;
        self.at += count as u64;
        Ok(count)
    }
}
