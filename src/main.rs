mod metadata;
mod database;
mod static_helper;
mod storage_engine;
mod file_chunker;

use crate::static_helper::{app_error};
use std::path::PathBuf;
use rusqlite::{Connection};


fn main() -> app_error::Result<()> {
    println!("Hello, world!");

    // let path_file: PathBuf = PathBuf::from(r"image\dummy-500MB.jpg");
    let mut path_file = PathBuf::from(r"file_storage\dummy-190MB.bin");
    let shard_dir = PathBuf::from(r"reed_solomon_shards");

    let path_db = Connection::open(r"metadata.db3")?;
    // let path_db = Connection::open_in_memory()?;
    path_db.execute("PRAGMA foreign_keys = ON;", ())?;


    let mut manager = storage_engine::StorageEngine::new(path_db, shard_dir)?;
    let _ = manager.chunk_file(&mut path_file)?;

    let dir_des = PathBuf::from(r"destination_storage");
    // let size = manager.db.get_segments(&path_file, 0, 2)?;
    // for i in size {
    //     println!("{}",i.hash_file_name)
    // }
    // manager.assemble_chunk(r"file_storage\dummy-190MB.bin",&dir_des, 0, manager.db.get_metadata(r"file_storage\dummy-190MB.bin")?.size)?;
    let size = manager.db.get_metadata_file(r"file_storage\dummy-190MB.bin")?.size;
    manager.assemble_chunk(r"file_storage\dummy-190MB.bin",&dir_des, 0, size)?;


    // for seg in segments {
    //     for sha in seg.shards {
    //         println!("{}", sha.shard_file_name)
    //     }
    // }
    Ok(())
}
