use std::fs::File;
use std::path::{Path, PathBuf};
use std::io::{Error, Write};
use crate::database::Database;
use blake3::Hasher;
use rusqlite::{self, Connection};
use crate::static_helper::{app_error};
use crate::file_chunker;
use crate::metadata::merkle_tree;

pub struct StorageEngine {
    pub db: Database,
    pub shard_dir: PathBuf,
}

#[allow(dead_code)]
impl StorageEngine {
    pub fn new (database: Connection, shard_dir: PathBuf) -> app_error::Result<Self> {
        Ok(Self {
            db: Database::new(database)?,
            shard_dir,
        })    
    }

    pub fn assemble_chunk <P1, P2> (&self, source_file_path: P1, destination_dir_path: P2, start_byte: u64, length: u64) 
    -> app_error::Result<()>
    where 
        P1: AsRef<Path>,
        P2: AsRef<Path>,
    {
        let normal_segment_size = self.db.get_metadata_file(&source_file_path)?.segment_size;
        let start_segment_index = start_byte/normal_segment_size;
        let length_segment_index = length.div_ceil(normal_segment_size);
        let mut hasher = Hasher::new();

        let valid_segments = self.db.get_metadata_shards(&source_file_path, start_segment_index as usize, length_segment_index as usize)?;

        let chunk_content = file_chunker::restore_file_chunk(&valid_segments, start_byte , length)?;

        hasher.update(&chunk_content);
        let chunk_name = hasher.finalize().to_hex().to_string();

        let mut new_file_path: PathBuf = destination_dir_path.as_ref().to_path_buf();
        new_file_path.push(chunk_name);
        new_file_path.set_extension("bin");
        let mut file = File::create(new_file_path)?;
        file.write_all(&chunk_content)?;
        
        Ok(())
    }

    pub fn getnerate_merkle_proof <P: AsRef<Path>> (&self, source_file_path: P, pos: usize) -> app_error::Result<Vec<[u8; 32]>> {
        let merkle_tree: Vec<u8> = self.db.get_metadata_file(source_file_path)?.merkle_tree;
        Ok(merkle_tree::getnerate_merkle_proof(&merkle_tree, pos)?)
    }

    pub fn chunk_file <P: AsRef<Path>> (&mut self, path_file: P) -> app_error::Result<()> {
        let mut path_file_buf: PathBuf = path_file.as_ref().to_path_buf();
        let mut shard_dir = self.shard_dir.clone();
        let Some(metadata) = file_chunker::chunk_file(&mut path_file_buf, &mut shard_dir)? else {
            return Err(app_error::AppError::Io(Error::other("Cant generate metadata")));
        };

        self.db.insert_file_db(&metadata)?;
        Ok(())
    }


}