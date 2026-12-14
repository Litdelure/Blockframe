
pub static CHUNK_SIZE: u64 = 33554432;
pub static PARITY_SHARDS: u64 = 2;
pub static DATA_SHARDS: u64 = 4;

pub fn get_power_of_two (num: u64) -> u64 {
    get_pw_two_helper(num, 1)
}

fn get_pw_two_helper (num: u64, curr_power_of_two: u64) -> u64 {
    if curr_power_of_two >= num {
        return curr_power_of_two;
    }
    return get_pw_two_helper(num, curr_power_of_two * 2)
}

pub mod app_error {
    use std::error::Error;
    use std::io;
    use rusqlite;
    use std::fmt;
    use hex;
    use reed_solomon_simd;

    pub type Result<T> = std::result::Result<T, AppError>;

    #[derive(Debug)]
    pub enum AppError {
        Io(io::Error),
        Db(rusqlite::Error),
        Hx(hex::FromHexError),
        Rs(reed_solomon_simd::Error)
    }

    impl fmt::Display for AppError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                AppError::Io(err) => write!(f, "I/O failure: {}", err),
                AppError::Db(err) => write!(f, "Database failure: {}", err),
                AppError::Hx(err) => write!(f, "Hex transition failure: {}", err),
                AppError::Rs(err) => write!(f, "Reed solomon failure: {}", err),
            }
        }
    }

    impl Error for AppError {
        fn source(&self) -> Option<&(dyn Error + 'static)> {        
            match self {
                AppError::Io(err) => Some(err),
                AppError::Db(err) => Some(err),
                AppError::Hx(err) => Some(err),
                AppError::Rs(err) => Some(err),
            }
        }
    }

    impl From<io::Error> for AppError {
        fn from(err: io::Error) -> Self {
            AppError::Io(err)
        }
    }

    impl From<rusqlite::Error> for AppError {
        fn from(err: rusqlite::Error) -> Self {
            AppError::Db(err)
        }
    }

    impl From<hex::FromHexError> for AppError {
        fn from(err: hex::FromHexError) -> Self {
            AppError::Hx(err)
        }
    }

    impl From<reed_solomon_simd::Error> for AppError {
        fn from(err: reed_solomon_simd::Error) -> Self {
            AppError::Rs(err)
        }
    }
}

pub mod file_chunker {
    use std::path::{PathBuf};
    use std::io::{BufReader, Error, ErrorKind, Read, Seek, SeekFrom, Write};
    use std::fs::{File};

    use blake3::{Hasher};
    use hex::encode;

    use crate::static_helper::app_error;
use crate::{metadata::{Metadata, MerkleTree, Segment}, static_helper::CHUNK_SIZE};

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
        segment_dir: &mut PathBuf,
        shard_dir: &mut PathBuf,
        merkle_tree: &mut MerkleTree,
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

        let file_hash = hash_and_write_file(&read_buffer[..total_read],segment_dir)?;
        let hash_segment_name = encode(&file_hash);

        let segment_path = convert_file_path_str(segment_dir, Some(&hash_segment_name))?;

        metadata_hasher.update(&read_buffer[total_read..]);
        let segment_metadata = Segment::new(hash_segment_name, offset, total_read as u64, read_buffer[..total_read].to_vec(), segment_path, shard_dir, read_buffer[..total_read].to_vec())?;

        merkle_tree.binary_array[merkle_tree.segment_start_at as usize + segment_index] = Some(file_hash);
        
        Ok(Some(segment_metadata))
    }

    pub fn chunk_file (path_file: &mut PathBuf, segment_dir: &mut PathBuf, shard_dir: &mut PathBuf) -> app_error::Result<Option<Metadata>> {
        let file: File = File::open(&mut *path_file)?;

        // Help to build merkle tree
        let segment_num = file.metadata()?.len().div_ceil(CHUNK_SIZE);
        let mut merkle_tree = MerkleTree::new(segment_num);

        // Needed to read the bytes from the original file
        let mut reader = BufReader::new(file);
        let mut metadata_hasher = Hasher::new();
        let mut segments = Vec::new();
        let mut offset = 0;
        let mut buffer = vec![0u8; CHUNK_SIZE as usize];

        // Generating segments
        for i in 0..CHUNK_SIZE {
            let Some(segment) = generate_segments(&mut buffer, &mut reader, &mut metadata_hasher, offset, &mut *segment_dir, shard_dir, &mut merkle_tree, i as usize)? else {
                break;
            };
            offset += segment.length as u64;
            segments.push(segment);
        }
        // Read nothing
        if offset <= 0 { return Ok(None); }
        
        // Get file hash and file name and generate merkle tree
        let hash_file_name = metadata_hasher.finalize().to_hex().to_string();
        merkle_tree.generate_merkle_tree()?;

        let Some(file_extension) = path_file.extension().and_then(|os_str| os_str.to_str()).map(str::to_owned) else {
            return Err(app_error::AppError::Io(Error::other("Cant retrieve segment hash to generate proof")));
        };

        let path_file_string = convert_file_path_str(&mut *path_file, None)?;

        let m: Metadata = Metadata::new(hash_file_name,offset, merkle_tree, path_file_string, file_extension, segments);

        Ok(Some(m))
    }

    pub fn read_segments (segment_size: u64, segments: Vec<[u8; 32]>, segment_dir_path: &mut PathBuf, start_byte: u64, length: u64) -> Result<Vec<u8>, Error> {
        let mut buffer = vec![0u8; (length - start_byte) as usize];
        let mut offset = 0;
        
        for (index, hash) in segments.iter().enumerate() {
            segment_dir_path.push(encode(hash));
            segment_dir_path.set_extension("bin");
            let open_result = File::open(&segment_dir_path);
            segment_dir_path.pop();

            let mut file = open_result?;
            
            if index == 0 {
                file.seek(SeekFrom::Start(start_byte % segment_size))?;
            }
            let mut reader: BufReader<File> = BufReader::new(file);
            if index == segments.len() - 1 {
                reader.by_ref().take(length % segment_size);
            }
            loop {
                match reader.read(&mut buffer[offset..]){
                    Ok(0) => break,
                    Ok(just_read) => offset += just_read,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e)
                }
            }
        }        
        Ok(buffer)

    }

    pub fn assemble_segments (buffer: &Vec<u8>, destination_dir_path: &PathBuf, extension: String) -> Result<(), Error> {
        let mut hashser = Hasher::new();
        hashser.update(buffer);

        let mut destination_file_path = destination_dir_path.clone();
        destination_file_path.push(hashser.finalize().to_hex().to_string());
        destination_file_path.set_extension(extension);

        let mut file = File::create(&destination_file_path)?;
        match file.write_all(buffer) {
            Ok(()) => (),
            Err(e) => return Err(e),
        }
        Ok(())
    }
}
