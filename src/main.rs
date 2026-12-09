mod segment;
mod metadata;
mod storage;
mod static_helper;
use std::path::PathBuf;
use rusqlite::{Connection, Result};

// C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\data



fn main() -> Result<()> {
    println!("Hello, world!");

    // let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\dummy-500MB.jpg");
    let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\dummy-190MB.bin");
    let path_dir: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\segments");
    // let path_file: PathBuf = PathBuf::from(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\image\dummy100gb.bin");
    // let path_db = Connection::open(r"C:\Users\lamvi\Personal projects and code\Main Projects\blockframe\metadata.db3")?;
    let path_db = Connection::open_in_memory()?;

    let mut manager = storage::Storage::new(path_db);
    let result = manager.add_file(path_file.clone(), path_dir.clone());
    let proof = manager.getnerate_merkle_proof(manager.data.get("2299b8695091fbbb026ea8da48abf39818c58d79de5d3fc6e2f7762b36a32cdb").unwrap().merkle_tree(), 5);



    let mut count = 0;
    let arr = proof.unwrap();
    for i in 0..arr.clone().len() {
        print!("{}: ", count);
        for e in 0..32 {
            if let Some(val) = arr.get(i) {
                print!("{}", format!("{:02x}", val[e]));
            }
        }
        count += 1;
        println!();
    }

    println!("Result: {:?}", result);

    Ok(())
}
