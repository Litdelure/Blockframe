// use std::collections::HashMap;
use std::path::{PathBuf};
use std::io::{Error};
use rusqlite::{self, Connection};

use crate::{metadata::{Metadata, MerkleTree, Segment, Shard}, static_helper::{CHUNK_SIZE, file_chunker, app_error}};



#[allow(dead_code)]
pub struct Storage {
    database: Connection,
    segment_dir: PathBuf,
    shard_dir: PathBuf,
}

#[allow(dead_code)]
impl Storage {
    pub fn new (database: Connection, segment_dir: PathBuf, shard_dir: PathBuf) -> Self {
        Self {
            database,
            segment_dir,
            shard_dir,
        }
    }

    fn add_segment_database (&self, s: &Segment) -> rusqlite::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS segments (
                segment_name TEXT PRIMARY KEY,
                offset INTEGER NOT NULL,
                length INTEGER NOT NULL,
                segment_path TEXT NOT NULL UNIQUE
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "INSERT INTO segments (
                    segment_name,
                    offset,
                    length,
                    segment_path
            ) VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT (segment_name) DO NOTHING;",
            (&s.hash_file_name, s.offset as i64, s.length as i64, s.segment_path.to_string())
        )?;
        Ok(())
    }

    fn add_shards_database (&self, sh: &Shard) -> rusqlite::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS shards (
                shard_name TEXT PRIMARY KEY,
                shard_path TEXT NOT NULL UNIQUE
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "INSERT INTO shards (
                    shard_name,
                    shard_path
            ) VALUES (?1, ?2)
            ON CONFLICT (shard_name) DO NOTHING;",
            (&sh.shard_file_name, &sh.shard_path.to_string())
        )?;
        Ok(())
    }

    fn add_shard_segment_database (& mut self, s: &Segment) -> app_error::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS segment_shard (
                segment_name TEXT NOT NULL,
                shard_name TEXT NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (segment_name, position),
                FOREIGN KEY (segment_name) REFERENCES segments(segment_name) ON DELETE CASCADE
                FOREIGN KEY (shard_name) REFERENCES shards(shard_name) ON DELETE CASCADE
            ) STRICT;", 
            ()
        )?;

        let tx = self.database.transaction()?;
        {
            let mut stmt = tx.prepare("
                INSERT INTO segment_shard (
                    segment_name,
                    shard_name,
                    position
                ) VALUES (?1, ?2, ?3)
                ON CONFLICT (segment_name, position) DO NOTHING
            ")?;
            for (index, shard ) in s.shards.iter().enumerate() {
                stmt.execute((&s.hash_file_name, &shard.shard_file_name, index as i64))?;
            }
        }
        tx.commit()?;

        Ok(())
    }

    fn add_metadata_database (&self, m: &Metadata) -> app_error::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS metadata (
                hash_file_name TEXT PRIMARY KEY,
                size INTEGER NOT NULL,
                merkle_tree BLOB NOT NULL,
                merkle_root BLOB NOT NULL,
                segment_num INTEGER NOT NULL,
                segment_size INTEGER NOT NULL,
                extension TEXT NOT NULL
            ) STRICT;", 
            ()
        )?;
        
        let binary_arr_hashes = m.generate_binary_arr_hashes()?;
        self.database.execute(
            "INSERT INTO metadata (
                hash_file_name,
                size,
                merkle_tree,
                merkle_root,
                segment_num,
                segment_size,
                extension
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ON CONFLICT (hash_file_name) DO NOTHING;", 
            (&m.file_name, m.size as i64, binary_arr_hashes, m.get_merkle_root()?, m.merkle_tree.segment_num as i64, CHUNK_SIZE as i64, &m.file_extension)
        )?;
        Ok(())
    }

    fn add_file_segment_database (&mut self, m: &Metadata) -> app_error::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS file_segment (
                hash_file_name TEXT NOT NULL,
                segment_position INTEGER NOT NULL,
                segment_name TEXT NOT NULL,
                PRIMARY KEY (hash_file_name, segment_position),
                FOREIGN KEY (hash_file_name) REFERENCES metadata(hash_file_name) ON DELETE CASCADE
            ) STRICT;", 
            ()
        )?;


        let tx = self.database.transaction()?;
        {
            let mut stmt = tx.prepare("
                INSERT INTO file_segment (
                    hash_file_name,
                    segment_position,
                    segment_name
                ) VALUES (?1, ?2, ?3)
                ON CONFLICT (hash_file_name, segment_position) DO NOTHING;
            ")?;

            for (index, segment ) in m.segments.iter().enumerate() {
                stmt.execute((&m.file_name, index as i64, &segment.hash_file_name))?;
            }
        }
        tx.commit()?;

        Ok(())
    }

    fn add_file_path_database (&self, m: &Metadata) -> app_error::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS file_path (
                stored_path TEXT NOT NULL,
                hash_file_name TEXT NOT NULL,
                PRIMARY KEY (stored_path, hash_file_name),
                FOREIGN KEY (hash_file_name) REFERENCES metadata(hash_file_name)
            ) STRICT;", 
            ()
        )?;
        self.database.execute("
            INSERT INTO file_path (
                stored_path,
                hash_file_name
            ) VALUES (?1, ?2)
            ON CONFLICT (stored_path, hash_file_name) DO NOTHING;", 
            (m.stored_path.to_string(), &m.file_name))?;
        Ok(())
    }

    pub fn add_file(&mut self, path_file: &mut PathBuf) -> app_error::Result<()> {
        let Some(m) = file_chunker::chunk_file(path_file, &mut self.segment_dir, &mut self.shard_dir)? else {
            return Ok(());
        };
        self.add_metadata_database(&m)?;
        for segment in m.segments.iter() {
            self.add_segment_database(&segment)?;
            for shard in segment.shards.iter() {
                self.add_shards_database(shard)?;
            }
            self.add_shard_segment_database(&segment)?;
        }
        self.add_file_segment_database(&m)?;
        self.add_file_path_database(&m)?;

        

        Ok(())
    }    

    fn get_merkle_tree (&self, source_file_path: &str) -> app_error::Result<Vec<u8>> {
        let select_merkle_tree_sql = "SELECT merkle_tree FROM metadata INNER JOIN file_path ON metadata.hash_file_name = file_path.hash_file_name WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_merkle_tree_sql)?;
        let merkle_tree: Vec<u8> = stmt.query_one(&[source_file_path], |row| Ok(row.get(0)?))?;
        Ok(merkle_tree)
    }

    pub fn getnerate_merkle_proof (&self, source_file_path: &str, pos: usize) -> app_error::Result<Vec<[u8; 32]>> {
        let merkle_tree: Vec<u8> = self.get_merkle_tree(source_file_path)?;
        Ok(MerkleTree::getnerate_merkle_proof(&merkle_tree, pos)?)
    }

    fn get_segment_hashes (&self, source_file_path: &PathBuf, start: usize, end_exclusive: usize) -> app_error::Result<Vec<[u8;32]>> {
        let Some(path_string) = source_file_path.to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };
        
        let merkle_tree: Vec<u8> = self.get_merkle_tree(path_string)?;
        let segment_start_at = (merkle_tree.len()/32 - 1) / 2;
        let mut segment_hashes: Vec<[u8; 32]> = Vec::with_capacity(end_exclusive - start);
        for i in start..=end_exclusive {
            segment_hashes.push(MerkleTree::merkle_node(&merkle_tree, segment_start_at+ start + i)?.clone());
        }
        Ok(segment_hashes)
    }

    fn get_file_extension (&self, source_file_path: &PathBuf) -> app_error::Result<String> {
        let Some(path_string) = source_file_path.to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_file_extension_sql = "SELECT extension FROM metadata INNER JOIN file_path ON metadata.hash_file_name = file_path.hash_file_name WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_file_extension_sql)?;
        let extension: String = stmt.query_one(&[path_string], |ext| ext.get(0))?;
        Ok(extension)
    }

    pub fn get_file_size (&self, source_file_path: &PathBuf) -> app_error::Result<i64> {
        let Some(path_string) = source_file_path.to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_file_extension_sql = "SELECT size FROM metadata INNER JOIN file_path ON metadata.hash_file_name = file_path.hash_file_name WHERE stored_path = :stored_path";
        let mut stmt = self.database.prepare(select_file_extension_sql)?;
        let size: i64 = stmt.query_one(&[path_string], |ext| ext.get(0))?;
        Ok(size)
    }

    pub fn get_segment_size (&self, source_file_path: &PathBuf) -> app_error::Result<i64> {
        let Some(path_string) = source_file_path.to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_file_extension_sql = "SELECT segment_size FROM metadata INNER JOIN file_path ON metadata.hash_file_name = file_path.hash_file_name WHERE stored_path = :stored_path";
        let mut stmt = self.database.prepare(select_file_extension_sql)?;
        let segment_size: i64 = stmt.query_one(&[path_string], |ext| ext.get(0))?;
        Ok(segment_size)
    }


    fn read_segments (&mut self, source_file_path: &PathBuf, start_byte: u64, length: u64) -> app_error::Result<Vec<u8>> {
        if start_byte >= length {
            return Err(app_error::AppError::Io(Error::other("Invalid read length")));
        }

        let segment_size = self.get_segment_size(source_file_path)? as u64;
        let valid_segments: Vec<[u8; 32]> = self.get_segment_hashes(source_file_path, (start_byte/segment_size) as usize, (length/segment_size) as usize)?;
        let buffer = file_chunker::read_segments(segment_size, valid_segments, &mut self.segment_dir, start_byte, length)?;

        Ok(buffer)
    }

    pub fn assembled_chunks (&mut self, destination_dir_path: &PathBuf, source_file_path: &PathBuf, start_byte: u64, length: u64) -> app_error::Result<()> {
        let resulting_bytes = self.read_segments(source_file_path, start_byte, length)?;
        let extension = self.get_file_extension(&source_file_path)?;
        file_chunker::assemble_segments(&resulting_bytes, destination_dir_path, extension)?;
        Ok(())
    }


}