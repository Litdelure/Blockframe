
#[allow(dead_code)]
pub struct Segment {
    id: u64,
    offset: u64,
    length: u32,
}


impl Segment {
    pub fn get_length (&self) -> u32 {
        self.length
    }

    pub fn new(id: u64, offset: u64, length: u32) -> Self {
        print!("id: {}, ", id);
        print!("offset: {}, ", offset);
        print!("length: {}\n", length);
        Self {
            id, 
            offset, 
            length,
        }
    }
}