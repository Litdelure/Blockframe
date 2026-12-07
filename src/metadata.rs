use crate::segment::Segment;


#[allow(dead_code)]
pub struct Metadata {
    file_name: String,
    size: u64,
    segments: Vec<Segment>
}

impl Metadata {
    pub fn new (file_name: String, size: u64, segments: Vec<Segment>) -> Self {
        Self {
            file_name,
            size,
            segments,
        }
    }
}