mod segment;
mod metadata;
mod storage;
mod static_helper;
use std::path::PathBuf;
use rusqlite::{Connection, Result};

// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data



fn main() -> Result<()> {
    println!("Hello, world!");

    let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\dummy-500MB.jpg");
    let path_dir: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\segments");
    // let path_db = Connection::open(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\metadata.db3")?;
    let path_db = Connection::open_in_memory()?;

    let mut manager = storage::Storage::new(path_db);
    let result = manager.add_file(path_file.clone(), path_dir.clone());
    println!("Result: {:?}", result);

    Ok(())
}
