mod segment;
mod metadata;
mod storage;
mod static_helper;
use std::path::PathBuf;
use rusqlite::{Connection};

// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data



fn main() -> static_helper::Result<()> {
    println!("Hello, world!");

    // let path_file: PathBuf = PathBuf::from(r"image\dummy-500MB.jpg");
    let path_file: PathBuf = PathBuf::from(r"image\dummy-190MB.bin");
    let path_dir: PathBuf = PathBuf::from(r"segments");
    // let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\dummy100gb.bin");
    let path_db = Connection::open(r"metadata.db3")?;
    // let path_db = Connection::open_in_memory()?;

    let mut manager = storage::Storage::new(path_db);
    let result = manager.add_file(path_file.clone(), path_dir.clone());
    let vec = match manager.getnerate_merkle_proof(r"segments\2299b8695091fbbb026ea8da48abf39818c58d79de5d3fc6e2f7762b36a32cdb", 5) {
        Ok(v) => {
            for ele in v.iter(){
                for i in 0..32 {
                    print!("{:02x?}", ele[i]); 
                }
                println!()
            }
        },
        Err(e) => println!("{}", e),
    };
    println!();

    println!("Result: {:?}", result);

    Ok(())
}
