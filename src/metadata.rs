use std::path::{PathBuf};
use std::io::{Error};
use crate::static_helper::{get_power_of_two, DATA_SHARDS, PARITY_SHARDS, app_error, file_chunker};

use blake3::{Hasher};
use hex::encode;
use reed_solomon_simd::ReedSolomonEncoder;


#[allow(dead_code)]
pub struct Metadata {
    pub file_name: String,
    pub size: u64,
    pub merkle_tree: MerkleTree,
    pub stored_path: String,
    pub file_extension: String,
    pub segments: Vec<Segment>,
}

#[allow(dead_code)]
pub struct MerkleTree {
    pub binary_array: Vec<Option<[u8; 32]>>,
    pub height: u64,
    pub segment_num: u64,
    pub segment_start_at: u64,
}

#[allow(dead_code)]
pub struct Segment {
    pub hash_file_name: String,
    pub offset: u64,
    pub length: u64,
    pub shards: Vec<Shard>,
    pub segment_path: String,
}

pub struct Shard {
    pub shard_file_name: String,
    pub shard_path: String,
}

impl Segment {
    pub fn new(hash_file_name: String, offset: u64, length: u64, mut shards: Vec<u8>, segment_path: String, shard_dir: &mut PathBuf, segment_content: Vec<u8>) -> app_error::Result<Self> {
        let alignment = (DATA_SHARDS as usize) * 2;
        let remainder = shards.len() % alignment;
        if remainder != 0 {
            shards.resize(shards.len() + (alignment - remainder), 0);
        }
        let mut instance: Segment = Self {
            hash_file_name,
            offset, 
            length,
            shards: Vec::new(),
            segment_path,
        };
        instance.create_shards(shard_dir, &segment_content)?;
        Ok(instance)
    }

    pub fn create_shards (&mut self, shard_dir: &mut PathBuf, segment_content: &Vec<u8>) -> app_error::Result<()> {
        if segment_content.len() <= 0 {
            return Err(app_error::AppError::Io(Error::other("Segment doesnt have any content?")))
        }
        let shard_size = segment_content.len() / DATA_SHARDS as usize;
        let mut encoder = ReedSolomonEncoder::new(DATA_SHARDS as usize, PARITY_SHARDS as usize, shard_size)?;

        for i in 0..(DATA_SHARDS as usize) {
            let start_pos = i * shard_size;
            let shard_data = &segment_content[start_pos..(start_pos+shard_size)];

            let shard_hash = file_chunker::hash_and_write_file(shard_data, shard_dir)?;
            let shard_file_name = encode(shard_hash);
            let shard_path = file_chunker::convert_file_path_str(shard_dir, Some(&shard_file_name))?;
            let new_shard = Shard::new(encode(shard_hash), shard_path);
            self.shards.push(new_shard);

            encoder.add_original_shard(shard_data)?;
        }

        let result = encoder.encode()?;
        let parity: Vec<&[u8]> = result.recovery_iter().collect();

        for parity_shard in parity {
            let shard_hash = file_chunker::hash_and_write_file(parity_shard, shard_dir)?;
            let shard_file_name = encode(shard_hash);
            let shard_path = file_chunker::convert_file_path_str(shard_dir, Some(&shard_file_name))?;
            let new_shard = Shard::new(shard_file_name, shard_path);
            self.shards.push(new_shard);
        }
        Ok(())
    }

}

impl Shard {
    pub fn new (shard_file_name: String, shard_path: String) -> Self {
        Self {
            shard_file_name,
            shard_path,
        }
    }
} 

impl Metadata {
    pub fn new (file_name: String, size: u64, merkle_tree: MerkleTree, stored_path: String, file_extension: String, segments: Vec<Segment>) -> Self {
        Self {
            file_name,
            size,
            merkle_tree,
            stored_path,
            file_extension,
            segments,
        }
    }

    pub fn merkle_tree_array(&self) -> &Vec<Option<[u8; 32]>> {
        &self.merkle_tree.binary_array
    }

    pub fn get_merkle_root(&self) -> Result<[u8; 32], Error> {
        let Some(Some(root)) = self.merkle_tree.binary_array.get(0) else {
            return Err(Error::other("Merkle tree does not contain root"));
        };
        Ok(root.clone())
    }

    pub fn generate_binary_arr_hashes (&self) -> Result<Vec<u8>, Error> {
        let mut bi_arr_hashes:Vec<u8> = vec!(0u8; (self.merkle_tree_array().len() * 32) as usize);

        for (index, hash) in self.merkle_tree_array().iter().enumerate() {
            if hash.is_none() {
                continue;
            }
            for i in 0..32 {
                bi_arr_hashes[index * 32 + i]  = hash.unwrap()[i];
            }
        }

        Ok(bi_arr_hashes)
    }

}

#[allow(dead_code)]
impl MerkleTree {
    pub fn new(segment_num: u64) -> Self {
        let leaf_num = get_power_of_two(segment_num);
        let tree_size = leaf_num * 2 - 1;

        Self {
            binary_array: vec![None; tree_size as usize], 
            height: (((tree_size + 1)).ilog2() - 1) as u64,
            segment_num,
            segment_start_at: tree_size - leaf_num
        }
    }
    
    fn generate_merkle_tree_level (&mut self, curr_pos: usize) -> Result<(), Error> {
        let merkle_array = &self.binary_array;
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

        if let Some(parent_node) = self.binary_array.get_mut(parent_pos) {
            *parent_node = Some(*hasher.finalize().as_bytes());
        };

        self.generate_merkle_tree_level(curr_pos + 2)
    }

    pub fn generate_merkle_tree (&mut self) -> Result<(), Error> {
        let mut curr_segment = (self.binary_array.len()-1)/2 as usize;
        for i in (0..self.height).rev() {
            self.generate_merkle_tree_level(curr_segment)?;
            if curr_segment > 0 {
                curr_segment -= 2usize.pow(i as u32);
            }  
        }
        Ok(())
    }

    pub fn merkle_node (merkle_tree: &Vec<u8>, index: usize) -> Result<&[u8;32], Error> {        
        let Some(node_hash) = merkle_tree.get(index * 32..).and_then(|slice| slice.first_chunk::<32>()) else {
            return Err(Error::other("Cant retrieve segment hash to generate proof"));
        };
        Ok (node_hash)
    }

    pub fn getnerate_merkle_proof (merkle_tree: &Vec<u8>, pos: usize) -> Result<Vec<[u8; 32]>, Error> {
        let start_segment = (merkle_tree.len()/32 - 1)/2;

        let proof_size = (((merkle_tree.len()/32) + 1).ilog2() - 1) as usize;
        let proof: Vec<[u8; 32]> = Vec::with_capacity(proof_size);
        Self::getnerate_merkle_proof_helper(&merkle_tree, pos + start_segment, proof)
    }

    fn getnerate_merkle_proof_helper (merkle_tree: &Vec<u8>, pos: usize, mut proof: Vec<[u8; 32]>) -> Result<Vec<[u8; 32]>, Error> {
        if  proof.len() >= proof.capacity() {
            return Ok(proof);
        }

        let curr_hash = Self::merkle_node(merkle_tree, pos)?;
        if  curr_hash == &[0u8; 32] { return Err(Error::other("Cant retrieve segment hash to generate proof")); }

        let next_pos = if pos % 2 == 1 {pos + 1} else {pos - 1};
        let mut next_hash = Self::merkle_node(merkle_tree, next_pos)?;

        if  next_hash == &[0u8; 32] { next_hash = curr_hash; } 
        proof.push(next_hash.clone());

        Self::getnerate_merkle_proof_helper(merkle_tree, (pos - 1)/2, proof)
    }

    pub fn print_merkle_tree (merkle_tree: &Vec<u8>) -> Result<(), Error> {
        let mut count = 0;
        for i in 0..merkle_tree.len(){
            if i % 32 == 0 {
                println!();
                print!("{}:", count);
                count += 1
            }
            print!("{:02x?}", merkle_tree[i]); 
        }
        println!();
        Ok(())
    }
}