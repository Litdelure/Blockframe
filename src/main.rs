mod segment;
mod metadata;
mod file;
mod static_helper;
use std::path::PathBuf;
// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data



fn main() {
    println!("Hello, world!");

    let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\mountain_picture.jpg");
    let path_dir: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\segments");

    let mut manager = file::FileManager::new(path_file.clone());
    let result = manager.add_file(path_file.clone(), path_dir.clone());
    println!("Result: {:?}", result);
}
