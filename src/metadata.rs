use std::path::PathBuf;
use std::io::Error;

#[allow(dead_code)]
pub struct Metadata {
    pub file_name: String,
    pub size: u64,
    pub start_segment: u64,
    pub merkle_tree: MerkleTree,
    pub stored_path: PathBuf,
}

#[allow(dead_code)]
pub struct MerkleTree {
    pub binary_array: Vec<Option<[u8; 32]>>,
    pub start_segment: u64,
    pub height: u32,
    pub segment_num: u64,
}


impl Metadata {
    pub fn new (file_name: String, size: u64, start_segment: u64, merkle_tree: MerkleTree, stored_path: PathBuf) -> Self {
        Self {
            file_name,
            size,
            start_segment,
            merkle_tree,
            stored_path,
        }
    }

    pub fn merkle_tree_array(&self) -> &Vec<Option<[u8; 32]>> {
        &self.merkle_tree.binary_array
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

        for i in 0..(self.merkle_tree_array().len()) {
            let arr = self.merkle_tree_array()[i];
            for e in 0..32 {
                if arr.is_none() {
                    if bi_arr_hashes[i*32 + e] != 0 {
                        println!("WTFFFFF?\n\n\n\n");
                        break
                    }
                } else {
                    let compare = arr.unwrap();
                    if bi_arr_hashes[i*32 + e] != compare[e] {
                        println!("WTFFFFF?\n\n\n\n");
                        break
                    }
                }
            }
        }

        Ok(bi_arr_hashes)
    }

}

impl MerkleTree {
    pub fn new(binary_array: Vec<Option<[u8; 32]>>, start_segment: u64, height: u32, segment_num: u64) -> Self {
        Self {
            binary_array, 
            start_segment,
            height,
            segment_num
        }
    }    
}