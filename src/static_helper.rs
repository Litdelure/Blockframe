use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
pub fn generate_id() -> u64 {
    NEXT_ID.fetch_add(1,Relaxed)
}

pub static CHUNK_SIZE: u64 = 65536;
