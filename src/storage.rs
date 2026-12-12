// use std::collections::HashMap;
use std::path::{PathBuf};
use std::io::{BufReader, Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::fs::{File, rename, create_dir, remove_dir_all};
use rusqlite::{self, Connection};

use blake3::{Hasher};
use hex::encode;

use crate::{metadata::{Metadata, MerkleTree, Segment}, static_helper::{self, CHUNK_SIZE}};



#[allow(dead_code)]
pub struct Storage {
    database: Connection,
    // pub data: HashMap<String, Metadata>,
}

#[allow(dead_code)]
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
                segment_num INTEGER NOT NULL,
                extension TEXT NOT NULL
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
                segment_num,
                extension
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT (stored_path) DO NOTHING;", 
            (m.stored_path.to_str(), m.file_name, m.size as i64, binary_arr_hashes, m.merkle_tree.segment_num as i64, m.file_extension)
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

        let mut file: File = File::create(path_directory.clone())?;

        // Create the segment
        match file.write_all(&read_buffer[..total_read]) {
            Ok(()) => (), 
            Err(e) => return Err(e),
        }

        metadata_hasher.update(segment_bytes);
        let segment_metadata = Segment::new(hash_segment_name, offset, total_read as u32, path_directory);
        merkle_tree.binary_array[merkle_tree.segment_start_at as usize + segment_index] = Some(*resulting_hash.as_bytes());
        Ok(Some(segment_metadata))
    }

    fn get_merkle_tree (&self, segment_dir_path: &str) -> static_helper::Result<Vec<u8>> {
        let select_merkle_tree_sql = "SELECT merkle_tree FROM Metadata WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_merkle_tree_sql)?;
        let merkle_tree: Vec<u8> = stmt.query_one(&[segment_dir_path], |row| Ok(row.get(0)?))?;
        Ok(merkle_tree)
    }

    pub fn getnerate_merkle_proof (&self, stored_path: &str, pos: usize) -> static_helper::Result<Vec<[u8; 32]>> {
        let merkle_tree: Vec<u8> = self.get_merkle_tree(stored_path)?;
        Ok(MerkleTree::getnerate_merkle_proof(&merkle_tree, pos)?)
    }

    pub fn add_file(&mut self, path_file: PathBuf, mut path_directory: PathBuf) -> static_helper::Result<()> {

        // Open input file then create a dummy folder to store all its segments (placeholder for later)
        // TODO: handle this more elagantly
        let file = File::open(&path_file)?;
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

        let Some(file_extension) = path_file.extension().and_then(|os_str| os_str.to_str()).map(str::to_owned) else {
            return Err(static_helper::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
        };

        let m: Metadata = Metadata::new(hash_file_name.clone(),offset, merkle_tree, new_path, file_extension);

        self.add_metadata_database(m)?;
        for segment in segments.iter() {
            self.add_segment_database(&segment)?;
        }

        Ok(())
    }    

    fn get_segment_hashes (&self, segment_dir_path: &PathBuf, start: usize, end_exclusive: usize) -> static_helper::Result<Vec<[u8;32]>> {
        let Some(path_string) = segment_dir_path.to_str() else {
            return Err(static_helper::AppError::Io(Error::other("Invalid path to segment directory")));
        };
        
        let merkle_tree: Vec<u8> = self.get_merkle_tree(path_string)?;
        let segment_start_at = (merkle_tree.len()/32 - 1) / 2;
        let mut segment_hashes: Vec<[u8; 32]> = Vec::with_capacity(end_exclusive - start);
        for i in start..=end_exclusive {
            segment_hashes.push(MerkleTree::merkle_node(&merkle_tree, segment_start_at+ start + i)?.clone());
        }
        Ok(segment_hashes)
    }

    fn get_file_extension (&self, segment_dir_path: &PathBuf) -> static_helper::Result<String> {
        let Some(path_string) = segment_dir_path.to_str() else {
            return Err(static_helper::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_file_extension_sql = "SELECT extension FROM Metadata WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_file_extension_sql)?;
        let extension: String = stmt.query_one(&[path_string], |ext| ext.get(0))?;
        Ok(extension)
    }

    pub fn get_file_size (&self, segment_dir_path: &PathBuf) -> static_helper::Result<i64> {
        let Some(path_string) = segment_dir_path.to_str() else {
            return Err(static_helper::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_file_extension_sql = "SELECT size FROM Metadata WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_file_extension_sql)?;
        let size: i64 = stmt.query_one(&[path_string], |ext| ext.get(0))?;
        Ok(size)
    }

    fn read_chunk (&self, segment_dir_path: &PathBuf, start_byte: u64, length: u64) -> static_helper::Result<Vec<u8>> {
        let valid_segments: Vec<[u8; 32]> = self.get_segment_hashes(segment_dir_path, (start_byte/CHUNK_SIZE) as usize, (length/CHUNK_SIZE) as usize)?;

        let mut buffer = vec![0u8; (length - start_byte) as usize];
        let mut curr_segment_file = segment_dir_path.clone();
        let mut offset = 0;
        
        for (index, hash) in valid_segments.iter().enumerate() {
            curr_segment_file.push(encode(hash));
            curr_segment_file.set_extension("bin");

            let mut file = File::open(&curr_segment_file)?;
            
            if index == 0 {
                file.seek(SeekFrom::Start(start_byte%CHUNK_SIZE))?;
            }
            let mut reader = BufReader::new(file);
            if index == valid_segments.len() - 1 {
                reader.by_ref().take(length%CHUNK_SIZE);
            }
            loop {
                match reader.read(&mut buffer[offset..]){
                    Ok(0) => break,
                    Ok(just_read) => offset += just_read,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(static_helper::AppError::Io(e))
                }
            }
            curr_segment_file.pop();
        }        
        Ok(buffer)
    }

    fn write_chunk (&self, buffer: &Vec<u8>, destination_dir_path: &PathBuf, extension: String) -> static_helper::Result<()> {
        let mut hashser = Hasher::new();
        hashser.update(buffer);

        let mut destination_file_path = destination_dir_path.clone();
        destination_file_path.push(hashser.finalize().to_hex().to_string());
        destination_file_path.set_extension(extension);

        let mut file = File::create(&destination_file_path)?;
        match file.write_all(buffer) {
            Ok(()) => (),
            Err(e) => return Err(static_helper::AppError::Io(e)),
        }
        Ok(())
    }

    pub fn assembled_chunks (&self, destination_dir_path: &PathBuf, segment_dir_path: &PathBuf, start_byte: u64, length: u64) -> static_helper::Result<()> {
        let resulting_bytes = self.read_chunk(segment_dir_path, start_byte, length)?;
        let extension = self.get_file_extension(&segment_dir_path)?;
        self.write_chunk(&resulting_bytes, destination_dir_path, extension)?;
        Ok(())
    }
}