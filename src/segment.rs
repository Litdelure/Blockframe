use std::path::PathBuf;

#[allow(dead_code)]
pub struct Segment {
    pub hash_file_name: String,
    pub offset: u64,
    pub length: u32,
    pub stored_path: PathBuf,
}


impl Segment {
    pub fn new(hash_file_name: String, offset: u64, length: u32, stored_path: PathBuf) -> Self {
        Self {
            hash_file_name,
            offset, 
            length,
            stored_path
        }
    }
}