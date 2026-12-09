use std::collections::HashMap;
use std::path::PathBuf;
use std::io::{self, Write, Read, BufWriter, BufReader, ErrorKind, Error};
use std::fs::File;
use rusqlite::{Connection, Result};

use blake3::{Hasher};

use crate::{metadata::{Metadata, MerkleTree}, segment::Segment, static_helper::{CHUNK_SIZE, get_power_of_two}};



#[allow(dead_code)]
pub struct Storage {
    database: Connection,
    pub data: HashMap<String, Metadata>,
}

impl Storage {
    pub fn new (database: Connection) -> Self {
        Self {
            database, 
            data: HashMap::new(),
        }
    }

    // pub fn add_metadata_database (&self, segment: Segment) -> Result<()> {
    //     self.database.execute(
    //         "CREATE TABLE IF NOT EXISTS Segments (
    //             id INTEGER PRIMARY KEY,
    //             hash_file_name TEXT NOT NULL,
    //             offset INTEGER NOT NULL,
    //             length INTEGER NOT NULL,
    //             stored_path TEXT NOT NULL
    //         );", 
    //         (),
    //     )?;


    //     self.database.execute(
    //         "(
    //             INSERT INTO Segments (
    //                 hash_file_name,
    //                 offset,
    //                 length,
    //                 stored_path
    //             )
    //         );",
    //         ()
    //     )?;
    //     Ok(())
    // }

    fn read_write_segment <R: Read> (
        &self,
        read_buffer: &mut [u8], 
        reader: &mut R,
        metadata_hasher: &mut Hasher,
        offset: u64,
        path_directory: &mut PathBuf,
        merkle_tree: &mut MerkleTree,
        tree_position: usize
    ) -> io::Result<Option<Segment>> {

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
        merkle_tree.binary_array_mut()[tree_position] = Some(*resulting_hash.as_bytes());
        Ok(Some(segment_metadata))
    }

    fn generate_merkle_tree_level (&self, merkle_tree: &mut MerkleTree, curr_pos: usize) -> Result<(), Error> {
        let mut merkle_array = merkle_tree.binary_array_mut();
        let Some(Some(curr_hash))=  merkle_array.get(curr_pos) else {
            return Ok(())
        };

        let mut hasher = Hasher::new();
        hasher.update(curr_hash);

        if let Some(Some(returned_hash)) = merkle_array.get(curr_pos + 1) {
            hasher.update(returned_hash);
        } else  {
            hasher.update(curr_hash);
        };

        let parent_pos = (curr_pos - 1) / 2;

        if let Some(parent_node) = merkle_array.get_mut(parent_pos) {
            *parent_node = Some(*hasher.finalize().as_bytes());
        };

        self.generate_merkle_tree_level(merkle_tree, curr_pos + 2)
    }

    fn generate_merkle_tree (&self, merkle_tree: &mut MerkleTree) -> Result<(), Error> {
        let mut curr_segment = merkle_tree.start_segment() as usize;
        for i in (0..merkle_tree.height()).rev() {
            self.generate_merkle_tree_level(merkle_tree, curr_segment)?;
            if curr_segment > 0 {
                curr_segment -= 2usize.pow(i);
            }  
        }
        Ok(())
    } 

    pub fn getnerate_merkle_proof (&self, merkle_tree: &MerkleTree, mut pos: usize) -> Result<Vec<[u8; 32]>, Error> {
        let tree_array = merkle_tree.binary_array();
        pos += merkle_tree.start_segment() as usize;
        if  tree_array.get(pos).and_then(|node| *node).is_none() ||
            pos < merkle_tree.start_segment() as usize {
            return Err(Error::new(ErrorKind::InvalidInput, "Invalid segment position to return merkle proof"));
        }

        let mut proof: Vec<[u8; 32]> = Vec::with_capacity(merkle_tree.height() as usize);
        self.getnerate_merkle_proof_helper(merkle_tree.binary_array(), pos, proof)
    }

    fn getnerate_merkle_proof_helper (&self, tree_array: &Vec<Option<[u8; 32]>>, pos: usize, mut proof: Vec<[u8; 32]>) -> Result<Vec<[u8; 32]>, Error> {
        if  proof.len() >= proof.capacity() {
            return Ok(proof);
        }

        let Some(curr_hash) = tree_array.get(pos).and_then(|hash_val| *hash_val) else {
            return Err(Error::new(ErrorKind::InvalidData, "getnerate_merkle_proof_helper function failed"));
        };

        let sibling_hash: [u8; 32] = {
            let next_pos = if pos % 2 == 1 {pos + 1} else {pos - 1};
            let next_hash = match tree_array.get(next_pos) {
                Some(None) => {curr_hash.clone()},
                Some(hash_val) => hash_val.unwrap(),
                None => {return Err(Error::new(ErrorKind::InvalidData, "getnerate_merkle_proof_helper function failed"));}
            };
            next_hash
        };
        proof.push(sibling_hash);
        self.getnerate_merkle_proof_helper(tree_array, (pos - 1)/2, proof)
    }


    pub fn add_file(&mut self, path_file: PathBuf, path_directory: PathBuf) -> Result<(), Error> {

        // Needed to perform read, write, hash
        let file = File::open(path_file)?;

        // Help to build merkle tree
        let segment_num = file.metadata()?.len().div_ceil(CHUNK_SIZE);
        let leaf_num: u64 = get_power_of_two(segment_num);
        let tree_size = leaf_num * 2 - 1;
        let mut merkle_tree = MerkleTree::new(
            vec![None; tree_size as usize], 
            tree_size - leaf_num,
            ((tree_size + 1)).ilog2() - 1,
            segment_num,
        );

        // Needed to read the bytes from the original file
        let mut reader = BufReader::new(file);
        let mut metadata_hasher = Hasher::new();
        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        

        for i in 0..CHUNK_SIZE {
            let Some(segment) = self.read_write_segment(
                &mut buffer, 
                &mut reader,
                &mut metadata_hasher,
                offset.clone(), 
                &mut path_directory.clone(),
                &mut merkle_tree,
                (tree_size - leaf_num + i) as usize
            )? else {
                break;
            };

            println!("wtf");

            offset += *segment.get_length() as u64;
            segments.push(segment);
        }

        if offset <= 0 {
            return Ok(());
        }

        // print!("{}\n",merkle_tree.len());
        // print!("{}\n",leaf_num);
        let segment_start_at = tree_size - leaf_num;
        
        self.generate_merkle_tree(&mut merkle_tree)?;

        // Get file hash and file name
        let hash_file_name = metadata_hasher.finalize().to_hex().to_string();
        let m: Metadata = 
            Metadata::new(hash_file_name.clone(),offset, segment_start_at, merkle_tree);

        let tree = m.merkle_tree();
        let mut count = 0;
        for i in 0..tree.binary_array().len() {
            print!("{}: ", count);
            for e in 0..32 {
                if let Some(Some(val)) = tree.binary_array().get(i) {
                    print!("{}", format!("{:02x}", val[e]));
                }
            }
            count += 1;
            println!();
        }


        println!("{}",hash_file_name.clone());
        self.data.insert(hash_file_name, m);

        Ok(())
    }    
}