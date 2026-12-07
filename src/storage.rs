use std::collections::HashMap;
use std::path::PathBuf;
use std::io::{self, Write, Read, BufWriter, BufReader, ErrorKind::Interrupted, Error};
use std::fs::{File};

use blake3::Hasher;

use crate::{metadata::Metadata, segment::Segment, static_helper::{CHUNK_SIZE}};

#[allow(dead_code)]
pub struct Storage {
    root: PathBuf,
    data: HashMap<String, Metadata>,
}

impl Storage {
    pub fn new (root: PathBuf) -> Self {
        Self {
            root, 
            data: HashMap::new(),
        }
    }

    fn read_write_segment <R: Read> (
        read_buffer: &mut [u8], 
        reader: &mut R,
        file_hasher: &mut Hasher,
        offset: u64,
        path_directory: &mut PathBuf,
    ) -> io::Result<Option<Segment>> {

        // Reading the file byte by byte
        let mut total_read: usize = 0;
        while total_read < read_buffer.len() {
            match reader.read(&mut read_buffer[total_read..]) {
                Ok(0) => break,
                Ok(just_read) => total_read += just_read,
                Err(e) if e.kind() == Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        // Read nothing
        if total_read <= 0 {
            return Ok(None)
        }

        // Hash the segment to return checksum/segment_name
        let mut segment_hasher = Hasher::new();
        let segment_bytes = &read_buffer[..total_read];
        let hash_segment_name =  segment_hasher.update(segment_bytes).finalize().to_hex().to_string();

        // Get the destination of the binary segment
        path_directory.push(&hash_segment_name);
        path_directory.set_extension("bin");
        let file: File = File::create(path_directory.clone())?;
        let mut writer = BufWriter::new(file);

        // Create the segment
        match writer.write_all(&read_buffer[..total_read]) {
            Ok(()) => (), 
            Err(e) => return Err(e),
        }

        file_hasher.update(segment_bytes);

        let segment_metadata: Segment = Segment::new(hash_segment_name, offset, total_read as u32, path_directory.clone());
        Ok(Some(segment_metadata))
    }


    pub fn add_file(&mut self, path_file: PathBuf, path_directory: PathBuf) -> Result<(), Error> {

        // Needed to perform read, write, hash
        let file = File::open(path_file)?;
        let mut reader = BufReader::new(file);
        let mut hasher = Hasher::new();
        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        loop {
            let Some(segment) = Self::read_write_segment(
                &mut buffer, 
                &mut reader,
                &mut hasher,
                offset.clone(), 
                &mut path_directory.clone(),
            )? else {
                break;
            };

            offset += *segment.get_length() as u64;
            segments.push(segment);
        }

        if offset <= 0 {
            return Ok(());
        }

        // Get file hash and file name
        let hash_file_name = hasher.finalize().to_hex().to_string();
        let m: Metadata = Metadata::new(hash_file_name.clone(),offset, segments);
        self.data.insert(hash_file_name, m);
        Ok(())
    }

    // pub fn read_data

    
}