#[allow(dead_code)]
pub struct Metadata {
    file_name: String,
    size: u64,
    segment_start_at: u64,
    merkle_tree: MerkleTree,
}

pub struct MerkleTree {
    binary_array: Vec<Option<[u8; 32]>>,
    start_segment: u64,
    height: u32,
    segment_num: u64,
}


impl Metadata {
    pub fn new (file_name: String, size: u64, segment_start_at: u64, merkle_tree: MerkleTree) -> Self {
        Self {
            file_name,
            size,
            segment_start_at,
            merkle_tree,
        }
    }

    pub fn merkle_tree (&self) -> &MerkleTree {
        &self.merkle_tree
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

    pub fn binary_array_mut(&mut self) -> &mut Vec<Option<[u8; 32]>> {
        &mut self.binary_array
    }

    pub fn binary_array (&self) -> &Vec<Option<[u8; 32]>> {
        &self.binary_array
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn start_segment (&self) -> u64 {
        self.start_segment
    }

    pub fn segment_num (&self) -> u64 {
        self.segment_num
    }

    
}