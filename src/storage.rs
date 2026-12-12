// use std::collections::HashMap;
use std::path::{PathBuf, Path};
use std::io::{Write, Read, BufWriter, BufReader, ErrorKind, Error};
use std::fs::{File, rename, create_dir, remove_dir_all};

use rusqlite::{self, Connection};

use blake3::{Hasher};

use crate::{metadata::{Metadata, MerkleTree}, segment::Segment, static_helper::{self, CHUNK_SIZE, get_power_of_two}};



#[allow(dead_code)]
pub struct Storage {
    database: Connection,
    // pub data: HashMap<String, Metadata>,
}

impl Storage {
    pub fn new (database: Connection) -> Self {
        Self {
            database, 
            // data: HashMap::new(),
        }
    }

    fn add_segment_database (&self, s: &Segment) -> rusqlite::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS Segments (
                stored_path TEXT PRIMARY KEY,
                hash_file_name TEXT NOT NULL,
                offset INTEGER NOT NULL,
                length INTEGER NOT NULL
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "INSERT INTO Segments (
                    stored_path,
                    hash_file_name,
                    offset,
                    length
            ) VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT (stored_path) DO NOTHING;",
            (s.stored_path.to_str(), s.hash_file_name.clone(), s.offset as i64, s.length)
        )?;
        Ok(())
    }

    fn add_metadata_database (&self, m: Metadata) -> static_helper::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS Metadata (
                stored_path TEXT PRIMARY KEY,
                file_name TEXT NOT NULL,
                size INTEGER NOT NULL,
                merkle_tree BLOB NOT NULL,
                segment_num INTEGER NOT NULL
            ) STRICT;", 
            ()
        )?;
        
        let binary_arr_hashes = m.generate_binary_arr_hashes()?;
        self.database.execute(
            "INSERT INTO Metadata (
                stored_path,
                file_name,
                size,
                merkle_tree,
                segment_num
            ) VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT (stored_path) DO NOTHING;", 
            (m.stored_path.to_str(), m.file_name, m.size as i64, binary_arr_hashes, m.merkle_tree.segment_num as i64)
        )?;

        Ok(())
    }

    fn update_segment_stored_path (&self, segments: &mut Vec<Segment>, new_path: &mut PathBuf) -> Result<(), Error> {
        for a_segment in segments.iter_mut() {
            new_path.push(a_segment.hash_file_name.clone());
            new_path.set_extension("bin");
            a_segment.stored_path = new_path.clone();
            new_path.pop();
        }
        Ok(())
    }

    fn read_write_segment <R: Read> (
        read_buffer: &mut [u8], 
        reader: &mut R,
        metadata_hasher: &mut Hasher,
        offset: u64,
        mut path_directory: PathBuf,
        merkle_tree: &mut MerkleTree,
        segment_index: usize
    ) -> Result<Option<Segment>, Error> {

        // Reading the file byte by byte
        let mut total_read: usize = 0;
        while total_read < read_buffer.len() {
            match reader.read(&mut read_buffer[total_read..]) {
                Ok(0) => break,
                Ok(just_read) => total_read += just_read,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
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
        let resulting_hash = segment_hasher.update(segment_bytes).finalize();
        let hash_segment_name =  resulting_hash.to_hex().to_string();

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

        metadata_hasher.update(segment_bytes);
        let segment_metadata = Segment::new(hash_segment_name, offset, total_read as u32, path_directory.clone());
        merkle_tree.binary_array[merkle_tree.segment_start_at as usize + segment_index] = Some(*resulting_hash.as_bytes());
        Ok(Some(segment_metadata))
    }

    fn get_merkle_tree (&self, stored_path: &str) -> static_helper::Result<Vec<u8>> {
        let select_merkle_tree_sql = "SELECT merkle_tree FROM Metadata WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_merkle_tree_sql)?;
        let merkle_tree: Vec<u8> = stmt.query_one(&[stored_path], |row| Ok(row.get(0)?))?;
        Ok(merkle_tree)
    }

    pub fn getnerate_merkle_proof (&self, stored_path: &str, pos: usize) -> static_helper::Result<Vec<[u8; 32]>> {
        let merkle_tree: Vec<u8> = self.get_merkle_tree(stored_path)?;
        Ok(MerkleTree::getnerate_merkle_proof(&merkle_tree, pos)?)
    }

    pub fn add_file(&mut self, path_file: PathBuf, mut path_directory: PathBuf) -> static_helper::Result<()> {

        // Open input file then create a dummy folder to store all its segments (placeholder for later)
        // TODO: handle this more elagantly
        let file = File::open(path_file.clone())?;
        path_directory.push("dummy");
        if path_directory.is_dir() {
            println!("dummy path already exists, plz delete");
            return Ok(());
        }
        create_dir(path_directory.clone())?;

        // Help to build merkle tree
        let segment_num = file.metadata()?.len().div_ceil(CHUNK_SIZE);
        let mut merkle_tree = MerkleTree::new(segment_num);

        // Needed to read the bytes from the original file
        let mut reader = BufReader::new(file);
        let mut metadata_hasher = Hasher::new();
        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        // Generating segments
        for i in 0..CHUNK_SIZE {
            let Some(segment) = Self::read_write_segment(&mut buffer, &mut reader, &mut metadata_hasher, offset, path_directory.clone(), &mut merkle_tree, i as usize)? else {
                break;
            };
            offset += segment.length as u64;
            segments.push(segment);
        }
        if offset <= 0 {
            return Ok(());
        }
        

        // Get file hash and file name and generate merkle tree
        let hash_file_name = metadata_hasher.finalize().to_hex().to_string();
        merkle_tree.generate_merkle_tree()?;

        // Changing dummy folder name to metadata hash
        // TODO: handle this more elagantly
        let mut new_path = path_directory.clone();
        new_path.pop(); new_path.push(hash_file_name.clone());
        if new_path.is_dir() {
            println!("path already exists, so im GONNA delete");
            remove_dir_all(new_path.clone())?;
        }
        rename(path_directory, new_path.clone())?;
        self.update_segment_stored_path(&mut segments, &mut new_path)?;

        let m: Metadata = Metadata::new(hash_file_name.clone(),offset, merkle_tree, new_path);

        self.add_metadata_database(m)?;
        for segment in segments.iter() {
            self.add_segment_database(&segment)?;
        }

        Ok(())
    }    

    // fn get_segment_hashes (&self, stored_path: &str) -> static_helper::Result<Vec<[u8;32]>> {
    //     let merkle_tree: Vec<u8> = self.get_merkle_tree(stored_path)?;

    //     let start_segment_index = 
    // }


    // pub fn read_chunk (&self, segment_dir_path: &str, start_byte: u64, end_byte: u64, segment_dir: PathBuf) -> static_helper::Result<String> {
    //     let select_segments = "
    //         SELECT 
        
    //     ";
        
    //     Ok("3".to_string())
    // }
}