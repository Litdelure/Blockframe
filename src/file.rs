use std::collections::HashMap; 
use crate::metadata::Metadata;
use std::path::PathBuf;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn generate_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[allow(dead_code)]
pub struct FileManager {
    root: PathBuf,
    data: HashMap<u64, Metadata>,
}

impl FileManager {
    pub fn new (root: PathBuf) -> Self {
        Self {
            root, 
            data: HashMap::new(),
        }
    }

    pub fn add_file (&mut self, path_file: PathBuf, path_directory:PathBuf) -> io::Result<bool> {
        let new_id = generate_id();
        let m = Metadata::new(path_file, path_directory)?;
        self.data.insert(new_id, m);
        Ok(true)        
    }
}