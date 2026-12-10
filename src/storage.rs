// use std::collections::HashMap;
use std::path::PathBuf;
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
                    hash_file_name,
                    offset,
                    length,
                    stored_path
            ) VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT (stored_path) DO NOTHING;",
            (s.hash_file_name.clone(), s.offset as i64, s.length, s.stored_path.to_str())
        )?;
        Ok(())
    }

    fn add_metadata_database (&self, m: Metadata) -> rusqlite::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS Metadata (
                file_name TEXT NOT NULL,
                size INTEGER NOT NULL,
                segment_start_at INTEGER NOT NULL,
                merkle_tree BLOB NOT NULL,
                stored_path TEXT PRIMARY KEY,
                segment_num INTEGER NOT NULL
            ) STRICT;", 
            ()
        )?;
        
        let binary_arr_hashes = m.generate_binary_arr_hashes().unwrap();
        self.database.execute(
            "INSERT INTO Metadata (
                file_name,
                size,
                segment_start_at,
                merkle_tree,
                stored_path,
                segment_num
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT (stored_path) DO NOTHING;", 
            (m.file_name, m.size as i64, m.start_segment as i32, binary_arr_hashes, m.stored_path.to_str(), m.merkle_tree.segment_num as i64)
        )?;

        Ok(())
    }

    fn get_merkle_proof_indeces_helper (&self, pos: u64, return_vec: &mut Vec<u64>) -> Result<(), Error> {
        if pos == 0 {
            return Ok(());
        }
        let next_pos = if pos % 2 == 1 {pos + 1} else {pos - 1};
        return_vec.push(next_pos);
        self.get_merkle_proof_indeces_helper((pos-1)/2, return_vec)
    }

    fn get_merkle_proof_indeces (&self, pos: u64, start_at: u64) -> Result<Vec<u64>, Error> {
        let mut return_vec = Vec::new();
        self.get_merkle_proof_indeces_helper(pos + start_at, &mut return_vec)?;
        Ok(return_vec)  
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
        &self,
        read_buffer: &mut [u8], 
        reader: &mut R,
        metadata_hasher: &mut Hasher,
        offset: u64,
        mut path_directory: PathBuf,
        merkle_tree: &mut MerkleTree,
        tree_position: usize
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
        merkle_tree.binary_array[tree_position] = Some(*resulting_hash.as_bytes());
        Ok(Some(segment_metadata))
    }

    fn generate_merkle_tree_level (&self, merkle_tree: &mut MerkleTree, curr_pos: usize) -> Result<(), Error> {
        let merkle_array = &merkle_tree.binary_array;
        let Some(Some(curr_hash))=  merkle_array.get(curr_pos) else {
            return Ok(())
        };

        let mut hasher = Hasher::new();
        hasher.update(curr_hash);

        if let Some(Some(sibling_hash)) = merkle_array.get(curr_pos + 1) {
            hasher.update(sibling_hash);
        } else  {
            hasher.update(curr_hash);
        };

        let parent_pos = (curr_pos - 1) / 2;

        if let Some(parent_node) = merkle_tree.binary_array.get_mut(parent_pos) {
            *parent_node = Some(*hasher.finalize().as_bytes());
        };

        self.generate_merkle_tree_level(merkle_tree, curr_pos + 2)
    }

    fn generate_merkle_tree (&self, merkle_tree: &mut MerkleTree) -> static_helper::Result<()> {
        let mut curr_segment = merkle_tree.start_segment as usize;
        for i in (0..merkle_tree.height).rev() {
            self.generate_merkle_tree_level(merkle_tree, curr_segment)?;
            if curr_segment > 0 {
                curr_segment -= 2usize.pow(i);
            }  
        }
        Ok(())
    }

    pub fn getnerate_merkle_proof (&self, stored_path: &str, pos: usize) -> static_helper::Result<Vec<[u8; 32]>> {
        let select_merkle_tree_sql = "SELECT merkle_tree, segment_start_at FROM Metadata WHERE stored_path == :stored_path";
        let mut stmt = self.database.prepare(select_merkle_tree_sql)?;
        let merkle_tree_data: (Vec<u8>, i64) = stmt.query_one(&[stored_path], |row| Ok((row.get(0)?, row.get(1)?)))?;

        let merkle_tree = merkle_tree_data.0;
        let start_segment = merkle_tree_data.1 as usize;

        let proof_size = (((merkle_tree.len()/32) + 1).ilog2() - 1) as usize;
        let proof: Vec<[u8; 32]> = Vec::with_capacity(proof_size);
        self.getnerate_merkle_proof_helper(&merkle_tree, pos + start_segment, proof)
    }

    fn getnerate_merkle_proof_helper (&self, merkle_tree: &Vec<u8>, pos: usize, mut proof: Vec<[u8; 32]>) -> static_helper::Result<Vec<[u8; 32]>> {
        if  proof.len() >= proof.capacity() {
            return Ok(proof);
        }

        let actual_cur_pos = pos * 32;
        let Some(curr_hash) = merkle_tree.get(actual_cur_pos..).and_then(|slice| slice.first_chunk::<32>()) else {
            return Err(static_helper::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
        };

        if  curr_hash == &[0u8; 32] {
            return Err(static_helper::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
        }

        let actual_next_pos = (if pos % 2 == 1 {pos + 1} else {pos - 1}) * 32;
        let Some(mut next_hash) = merkle_tree.get(actual_next_pos..(actual_next_pos+32)).and_then(|slice| slice.first_chunk::<32>()) else {
            return Err(static_helper::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
        };

        if  next_hash == &[0u8; 32] {
            next_hash = curr_hash;
        } 
        proof.push(next_hash.clone());

        self.getnerate_merkle_proof_helper(merkle_tree, (pos - 1)/2, proof)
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
        let leaf_num: u64 = get_power_of_two(segment_num);
        let tree_size = leaf_num * 2 - 1;
        let segment_start_at = tree_size - leaf_num;
        let mut merkle_tree = MerkleTree::new(vec![None; tree_size as usize], segment_start_at,((tree_size + 1)).ilog2() - 1, segment_num,);

        // Needed to read the bytes from the original file
        let mut reader = BufReader::new(file);
        let mut metadata_hasher = Hasher::new();
        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        // Generating segments
        for i in 0..CHUNK_SIZE {
            let Some(segment) = self.read_write_segment(&mut buffer, &mut reader, &mut metadata_hasher, offset.clone(), path_directory.clone(), &mut merkle_tree,(segment_start_at + i) as usize)? else {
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
        self.generate_merkle_tree(&mut merkle_tree)?;

        // let tree = &m.merkle_tree;
        // let mut count = 0;
        // for i in 0..tree.binary_array.len() {
        //     print!("{}: ", count);
        //     for e in 0..32 {
        //         if let Some(Some(val)) = tree.binary_array.get(i) {
        //             print!("{}", format!("{:02x}", val[e]));
        //         }
        //     }
        //     count += 1;
        //     println!();
        // }
        // self.data.insert(hash_file_name.clone(), m);

        // Changing dummy folder name to metadata hash
        // TODO: handle this more elagantly
        let mut new_path = path_directory.clone();
        new_path.pop();
        new_path.push(hash_file_name.clone());
        if new_path.is_dir() {
            println!("path already exists, so im GONNA delete");
            remove_dir_all(new_path.clone())?;
        }
        rename(path_directory, new_path.clone())?;
        self.update_segment_stored_path(&mut segments, &mut new_path)?;

        let m: Metadata = Metadata::new(hash_file_name.clone(),offset, segment_start_at, merkle_tree, new_path);

        self.add_metadata_database(m)?;
        for segment in segments.iter() {
            self.add_segment_database(&segment)?;
        }

        Ok(())
    }    
}