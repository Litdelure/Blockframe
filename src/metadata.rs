use std::path::{PathBuf};
use std::io::{Error};
use crate::static_helper::{DATA_SHARDS, PARITY_SHARDS, app_error};
use crate::file_chunker;

use hex::encode;
use reed_solomon_simd::ReedSolomonEncoder;


#[allow(dead_code)]
pub struct Metadata {
    pub file_name: String,
    pub size: u64,
    pub merkle_tree: Vec<u8>,
    pub merkle_root: [u8; 32],
    pub segment_size: u64,
    pub file_extension: String,
    pub stored_path: String,
    pub segments: Vec<Segment>,
}

#[allow(dead_code)]
pub struct Segment {
    pub hash_file_name: String,
    pub offset: u64,
    pub length: u64,
    pub shards: Vec<Shard>,
    pub data_shard_num: u64,
    pub parity_shard_num: u64,
}

pub struct Shard {
    pub shard_file_name: String,
    pub shard_path: String,
    pub position: u64
}

impl Segment {
    pub fn new(hash_file_name: String, offset: u64, length: u64, mut shards: Vec<u8>, shard_dir: &mut PathBuf, segment_content: Vec<u8>) -> app_error::Result<Self> {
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
            data_shard_num: DATA_SHARDS,
            parity_shard_num: PARITY_SHARDS,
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
            let new_shard = Shard::new(encode(shard_hash), shard_path, i as u64);
            self.shards.push(new_shard);

            encoder.add_original_shard(shard_data)?;
        }

        let result = encoder.encode()?;
        let parity: Vec<&[u8]> = result.recovery_iter().collect();

        for (index,parity_shard) in parity.iter().enumerate() {
            let shard_hash = file_chunker::hash_and_write_file(parity_shard, shard_dir)?;
            let shard_file_name = encode(shard_hash);
            let shard_path = file_chunker::convert_file_path_str(shard_dir, Some(&shard_file_name))?;
            let new_shard = Shard::new(shard_file_name, shard_path, DATA_SHARDS + index as u64);
            self.shards.push(new_shard);
        }
        Ok(())
    }

}

impl Shard {
    pub fn new (shard_file_name: String, shard_path: String, position: u64) -> Self {
        Self {
            shard_file_name,
            shard_path,
            position,
        }
    }
} 

#[allow(dead_code)]
impl Metadata {
    pub fn new (file_name: String, size: u64, merkle_tree: Vec<u8>, segment_size: u64, stored_path: String, file_extension: String, segments: Vec<Segment>) -> Result<Self, Error> {
        let root_result: Option<[u8; 32]> = merkle_tree.get(0..32).and_then(|byte| byte.try_into().ok());
        let Some(root) = root_result else { 
            return  Err(Error::other("Cant find root?"));
        };

        let metadata = Self {
            file_name,
            size,
            merkle_tree,
            merkle_root: root,
            segment_size,
            file_extension,
            stored_path,
            segments,
        };
        Ok(metadata)
    }

    pub fn get_merkle_root(&self) -> Result<[u8; 32], Error> {
        let Some(hash) = self.merkle_tree.get(0..32) else {
            return Err(Error::other("Merkle tree does not contain root"));
        };

        let mut root = [0u8; 32];
        for i in 0..32 {
            root[i] = hash[i]
        }
        Ok(root)
    }

}

#[allow(dead_code)]
pub mod merkle_tree {
    use crate::{static_helper::get_power_of_two};
    use std::io::{Error};

    use blake3::Hasher;

    fn generate_merkle_tree_level (merkle_array: &mut Vec<Option<[u8; 32]>>, curr_pos: usize) -> Result<(), Error> {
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

        if let Some(parent_node) = merkle_array.get_mut(parent_pos) {
            *parent_node = Some(*hasher.finalize().as_bytes());
        };

        generate_merkle_tree_level(merkle_array, curr_pos + 2)
    }

    pub fn generate_merkle_tree (merkle_array: &mut Vec<Option<[u8; 32]>>) -> Result<(), Error> {
        let mut curr_segment = (merkle_array.len()-1)/2 as usize;
        let tree_height = (((merkle_array.len() + 1)).ilog2() - 1) as usize;

        for i in (0..tree_height).rev() {
            generate_merkle_tree_level(merkle_array, curr_segment)?;
            if curr_segment > 0 {
                curr_segment -= 2usize.pow(i as u32);
            }  
        }
        Ok(())
    }

    pub fn generate_empty_tree_array(segment_num: u64) -> Vec<Option<[u8; 32]>> {
        let leaf_num = get_power_of_two(segment_num);
        let tree_size = leaf_num * 2 - 1;
        vec![None; tree_size as usize]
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
        getnerate_merkle_proof_helper(&merkle_tree, pos + start_segment, proof)
    }

    fn getnerate_merkle_proof_helper (merkle_tree: &Vec<u8>, pos: usize, mut proof: Vec<[u8; 32]>) -> Result<Vec<[u8; 32]>, Error> {
        if  proof.len() >= proof.capacity() {
            return Ok(proof);
        }

        let curr_hash = merkle_node(merkle_tree, pos)?;
        if  curr_hash == &[0u8; 32] { return Err(Error::other("Cant retrieve segment hash to generate proof")); }

        let next_pos = if pos % 2 == 1 {pos + 1} else {pos - 1};
        let mut next_hash = merkle_node(merkle_tree, next_pos)?;

        if  next_hash == &[0u8; 32] { next_hash = curr_hash; } 
        proof.push(next_hash.clone());

        getnerate_merkle_proof_helper(merkle_tree, (pos - 1)/2, proof)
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

    pub fn generate_binary_arr_hashes (merkle_tree_array: &Vec<Option<[u8;32]>>) -> Result<Vec<u8>, Error> {
        let mut bi_arr_hashes:Vec<u8> = vec!(0u8; (merkle_tree_array.len() * 32) as usize);

        for (index, hash) in merkle_tree_array.iter().enumerate() {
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