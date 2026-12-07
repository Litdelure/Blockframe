use std::path::PathBuf;

#[allow(dead_code)]
pub struct Segment {
    hash_filename: String,
    offset: u64,
    length: u32,
    stored_path: PathBuf,
}


impl Segment {
    pub fn get_length (&self) -> &u32 {
        &self.length
    }

    pub fn new(hash_filename: String, offset: u64, length: u32, stored_path: PathBuf) -> Self {
        Self {
            hash_filename,
            offset, 
            length,
            stored_path
        }
    }
}