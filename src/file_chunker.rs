use std::path::{PathBuf};
use std::io::{BufReader, Error, ErrorKind, Read, Write};
use std::fs::{File};
use std::collections::{HashMap, hash_map::Entry};

use blake3::{Hasher};
use reed_solomon_simd::ReedSolomonDecoder;

use crate::metadata::Shard;
use crate::static_helper::{app_error};
use crate::{metadata::{Metadata, merkle_tree, Segment}, static_helper::CHUNK_SIZE};

// pub fn get_shard_size (segment_size: u64, data_shard_num: u64) -> usize {
//     let alignment = data_shard_num * 2;
//     let remainder = segment_size % alignment;
//     ((segment_size + (alignment - remainder))/data_shard_num) as usize
// }

pub fn get_shard_size(segment_size: u64, data_shard_num: u64) -> u64 {
    let alignment: u64 = data_shard_num * 2;
    let padded_size = segment_size.div_ceil(alignment) * alignment;
    padded_size / data_shard_num
}

pub fn convert_file_path_str (path: &mut PathBuf, file_name: Option<&String>) -> Result<String, Error> {
    if !file_name.is_none() {
        path.push(file_name.unwrap());
        path.set_extension("bin");
    }
    let new_path = path
        .to_str()
        .ok_or_else(|| Error::other("Invalid UTF-8 path"))?
        .to_owned();

    if !file_name.is_none() {
        path.pop();
    }
    Ok(new_path)
}

pub fn hash_and_write_file (bytes: &[u8], des_file_path: &mut PathBuf) -> Result<[u8; 32], Error> {

    // Hash the segment to return checksum/segment_name
    let mut segment_hasher = Hasher::new();
    let resulting_hash = segment_hasher.update(bytes).finalize();
    let hash_segment_name =  resulting_hash.to_hex().to_string();

    // Get the destination of the binary segment
    des_file_path.push(&hash_segment_name);
    des_file_path.set_extension("bin");

    // Create the segment
    if !des_file_path.is_file() {
        let mut file: File = File::create(&des_file_path)?;
        file.write_all(bytes)?;            
    }
    des_file_path.pop();
    Ok(*resulting_hash.as_bytes())
}

fn generate_segments <R: Read> (
    read_buffer: &mut Vec<u8>, 
    reader: &mut R,
    metadata_hasher: &mut Hasher,
    offset: u64,
    shard_dir: &mut PathBuf,
    merkle_tree_array: &mut Vec<Option<[u8; 32]>>,
    segment_index: usize
) -> app_error::Result<Option<Segment>> {

    // Reading the file byte by byte
    let mut total_read: usize = 0;
    while total_read < read_buffer.len() {
        match reader.read(&mut read_buffer[total_read..]) {
            Ok(0) => break,
            Ok(just_read) => total_read += just_read,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(app_error::AppError::Io(e)),
        }
    }
    // Read nothing
    if total_read <= 0 { return Ok(None) }

    let mut segment_hasher = Hasher::new();
    let hash_result = segment_hasher.update(&read_buffer[..total_read]).finalize();
    let segment_byte_hash = hash_result.as_bytes();
    let segment_name = hash_result.to_hex().to_string();

    metadata_hasher.update(&read_buffer[..total_read]);
    let segment_metadata = Segment::new(segment_name, offset, total_read as u64, read_buffer[..total_read].to_vec(), shard_dir, read_buffer[..total_read].to_vec())?;

    let leaf_start_at = merkle_tree_array.len()/2;
    merkle_tree_array[leaf_start_at + segment_index] = Some(*segment_byte_hash);
    
    Ok(Some(segment_metadata))
}

pub fn chunk_file (path_file: &mut PathBuf, shard_dir: &mut PathBuf) -> app_error::Result<Option<Metadata>> {
    let file: File = File::open(&mut *path_file)?;

    // Help to build merkle tree
    let segment_num = file.metadata()?.len().div_ceil(CHUNK_SIZE);
    let mut null_merkle_tree_array = merkle_tree::generate_empty_tree_array(segment_num);

    // Needed to read the bytes from the original file
    let mut reader = BufReader::new(file);
    let mut metadata_hasher = Hasher::new();
    let mut segments = Vec::new();
    let mut offset = 0;
    let mut buffer = vec![0u8; CHUNK_SIZE as usize];

    // Generating segments
    for i in 0..CHUNK_SIZE {
        let Some(segment) = generate_segments(&mut buffer, &mut reader, &mut metadata_hasher, offset, shard_dir, &mut null_merkle_tree_array, i as usize)? else {
            break;
        };
        offset += segment.length as u64;
        segments.push(segment);
    }
    // Read nothing
    if offset <= 0 { return Ok(None); }
    
    // Get file hash and file name and generate merkle tree
    let hash_file_name = metadata_hasher.finalize().to_hex().to_string();
    merkle_tree::generate_merkle_tree(&mut null_merkle_tree_array)?;
    let merkle_tree_arr = merkle_tree::generate_binary_arr_hashes(&null_merkle_tree_array)?;

    let Some(file_extension) = path_file.extension().and_then(|os_str| os_str.to_str()).map(str::to_owned) else {
        return Err(app_error::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
    };

    let path_file_string = convert_file_path_str(&mut *path_file, None)?;
    println!("hash_file_name: {}", hash_file_name.clone());
    let m: Metadata = Metadata::new(hash_file_name,offset, merkle_tree_arr, segment_num, path_file_string, file_extension, segments)?;

    Ok(Some(m))
}

fn retreive_shard_content (shard_metadata: &Vec<Shard>) -> app_error::Result<HashMap<(String, u64), Vec<u8>>> {
    let mut shard_content: HashMap<(String, u64), Vec<u8>> = HashMap::new();
    
    for shard in shard_metadata {
        let Ok(mut file) = File::open(&shard.shard_path) else  {
            continue;
        };

        let mut buffer: Vec<u8> = Vec::new();
        let Ok(_) = file.read_to_end(&mut buffer) else {
            continue;
        };

        match shard_content.entry((shard.shard_file_name.clone(), shard.position)) {
            Entry::Occupied(entry) => {
                entry.remove();
                println!("Duplicate shard somehow?")
            },
            Entry::Vacant(entry) => {entry.insert(buffer);},
        };

    }

    Ok(shard_content)
}

pub fn restore_file_chunk (segments: &Vec<Segment>, start_byte: u64, length: u64) -> app_error::Result<Vec<u8>> {

    let mut file_content: Vec<u8> = Vec::with_capacity((length - start_byte) as usize);
    let mut decoder: ReedSolomonDecoder = ReedSolomonDecoder::new(4, 2, 10)?;
    for (index, seg) in segments.into_iter().enumerate() {
        let start = if index == 0 { start_byte - seg.offset } else { 0 };
        let end = seg.length.min(length - seg.offset);

        let shard_size = get_shard_size(seg.length, seg.data_shard_num);
        decoder.reset(seg.data_shard_num as usize, seg.parity_shard_num as usize, shard_size as usize)?;
        let metadata_shards = retreive_shard_content(&seg.shards)?;
        restore_segement(&mut decoder, &metadata_shards, &mut file_content, seg.data_shard_num, start, end, shard_size)?;
    }        
    Ok(file_content)
}

pub fn restore_segement (
    decoder: &mut ReedSolomonDecoder,
    metadata_shards: &HashMap<(String, u64), Vec<u8>>,
    file_content: &mut Vec<u8>,
    data_shard_num: u64, 
    segment_start_byte: u64, 
    length: u64,
    shard_size: u64
) -> app_error::Result<()> {
    let mut segment_hasher = Hasher::new();

    let mut hasher: Hasher = Hasher::new();
    let mut valide_shards_num = 0;
    let mut ordered_shards: Vec<&[u8]>  = vec![&[]; data_shard_num as usize];

    for (shard_metadata, shard_content) in metadata_shards {
        hasher.update(shard_content);
        let shard_name = hasher.finalize().to_hex().to_string();
        hasher.reset();
        
        if shard_name != *shard_metadata.0 {
            continue;
        }
        if shard_metadata.1 < data_shard_num && shard_metadata.1 != 3 && shard_metadata.1 != 1 {
            decoder.add_original_shard(shard_metadata.1 as usize, shard_content)?;
            ordered_shards[shard_metadata.1 as usize] = shard_content;
        }
        if shard_metadata.1 >= data_shard_num {
            let recovery_idx = (shard_metadata.1 - data_shard_num) as usize;
            decoder.add_recovery_shard(recovery_idx, shard_content)?;
        }
        valide_shards_num += 1;
    }

    if valide_shards_num < data_shard_num {
        return Err(app_error::AppError::Io(Error::other("Not enough shards to recover original segment")));
    }

    let result = decoder.decode()?;
    
    let shard_content = result.restored_original_iter();
    for (pos, content) in shard_content {
        ordered_shards[pos] = content;
    }
    
    for sha in &ordered_shards {
        segment_hasher.update(sha);
    }
    println!("Recovered segment file name: {}", segment_hasher.finalize().to_hex().to_string());

    let start_shard_pos = (segment_start_byte / shard_size) as usize;
    let end_shard_pos = (length / shard_size) as usize;
    
    for i in start_shard_pos..end_shard_pos {
        let slice = if i == 0 {
            &ordered_shards[i][((segment_start_byte % shard_size) as usize)..]
        } else if i == end_shard_pos - 1 {
            &ordered_shards[i][((length % shard_size) as usize)..]
        } else {
            &ordered_shards[i]
        };
        file_content.extend_from_slice(slice);
    }
    Ok(())
}



