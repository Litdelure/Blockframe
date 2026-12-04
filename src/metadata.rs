use crate::segment::Segment;
use crate::static_helper::{generate_id, CHUNK_SIZE};
use std::io::Write;
use std::path::{PathBuf};
use std::fs::{File};
use std::io::{self, Read, BufWriter, BufReader, ErrorKind::Interrupted};

#[allow(dead_code)]
pub struct Metadata {
    size: u64,
    segments: Vec<Segment>
}

impl Metadata {
    // fn write_chunk<W: Write>(writer: &mut W, read_buffer: &mut [u8]) {
    //     let mut total_write = 0;

    //     while total_write < read_buffer.len() {
    //         match writer.write(read_buffer)
    //     }
    // }

    fn read_write_chunk <R: Read> (
        read_buffer: &mut [u8], 
        reader: &mut R, 
        id: u64,
        offset: u64,
        path_directory: &mut PathBuf
    ) -> io::Result<Option<Segment>> {


        let mut total_read: usize = 0;

        while total_read < read_buffer.len() {
            match reader.read(&mut read_buffer[total_read..]) {
                Ok(0) => break,
                Ok(just_read) => {
                    total_read += just_read
                },
                Err(e) if e.kind() == Interrupted => continue,
                Err(e) => return Err(e),
            }
        }

        if total_read > 0 {
            path_directory.push(id.to_string());
            path_directory.set_extension("bin");
            let file = File::create(path_directory)?;
            let mut writer = BufWriter::new(file);
            match writer.write_all(&read_buffer[..total_read]) {
                Ok(()) => (), 
                Err(e) if e.kind() == Interrupted => (),
                Err(e) => return Err(e),
            }
            let segment_metadata: Segment = Segment::new(id, offset, total_read as u32);
            return Ok(Some(segment_metadata))
        }

        Ok(None)
    }


    pub fn new (path_file: PathBuf, path_directory: PathBuf) -> io::Result<Self> {

        // Path to file to segment
        let file = File::open(path_file)?;
        let mut reader = BufReader::new(file);

        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        loop {
            let segment: Option<Segment> = Self::read_write_chunk(&mut buffer, &mut reader, generate_id(), offset.clone(), &mut path_directory.clone())?;
            match segment {
                None => break, 
                Some(segm) => {
                    offset += segm.get_length() as u64;
                    segments.push(segm);
                }
            }
        }

        Ok(Self {
            size: offset as u64,
            segments,
        })
        
    }

}