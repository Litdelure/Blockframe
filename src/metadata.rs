use crate::segment::Segment;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::fs::File;
use std::io::{self, BufReader, Read, ErrorKind::Interrupted};
use crate::CHUNK_SIZE;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn generate_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[allow(dead_code)]
pub struct Metadata {
    size: u64,
    segments: Vec<Segment>
}

impl Metadata {
    fn read_write_chunk <R: Read> (buffer: &mut [u8], reader: &mut R) -> io::Result<usize> {
        let mut total_read = 0;

        while total_read < buffer.len() {
            match reader.read(&mut buffer[total_read..]) {
                Ok(0) => break,
                Ok(just_read) => total_read += just_read,
                Err(e) if e.kind() == Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(total_read)
    }


    pub fn new (path: PathBuf) -> io::Result<Self> {
        let file = File::open(path)?;
        let mut reader = BufReader::new(file);

        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        loop {
            let bytes_read = Self::read_write_chunk(&mut buffer, &mut reader)?;
            if bytes_read == 0 {
                break;
            }
            
            let segment = Segment::new(generate_id(), offset, bytes_read as u32);
            offset += bytes_read as u64;
            segments.push(segment)
        }

        Ok(Self {
            size: offset as u64,
            segments,
        })
        
    }

}