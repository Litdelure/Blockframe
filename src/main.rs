mod metadata;
mod storage;
mod static_helper;
use std::path::PathBuf;
use rusqlite::{Connection};

// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data



fn main() -> static_helper::Result<()> {
    println!("Hello, world!");

    // let path_file: PathBuf = PathBuf::from(r"image\dummy-500MB.jpg");
    let path_file: PathBuf = PathBuf::from(r"image\IMG_5122.jpg");
    let path_dir: PathBuf = PathBuf::from(r"segments");
    // let path_db = Connection::open(r"metadata.db3")?;
    let path_db = Connection::open_in_memory()?;

    let mut manager = storage::Storage::new(path_db);
    let result = manager.add_file(path_file.clone(), path_dir.clone());

    let segment_des: PathBuf = PathBuf::from(r"segments\8c8eee28a87d4ebd1692692c9c8fb0338c878fb96fb7d8b2d78e3c087b249378");
    let dir_des = PathBuf::from(r"assembled_segment");
    let size = manager.get_file_size(&segment_des)?;
    println!("size?: {}", size);
    manager.assembled_chunks(&dir_des,&segment_des, 0, size as u64)?;

    println!("Result: {:?}", result);

    Ok(())
}
