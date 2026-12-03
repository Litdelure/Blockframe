mod segment;
mod metadata;
mod file;
use std::path::PathBuf;
// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data
static CHUNK_SIZE: u64 = 65536;



fn main() {
    println!("Hello, world!");
    println!("Hello, world!");

    let path: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\z5957812055851_415d7fb62bfbed86cd438ecac091ea86.jpg");

    let mut manager = file::FileManager::new(path.clone());
    let result = manager.add_file(path.clone());
    println!("Result: {:?}", result);
}
