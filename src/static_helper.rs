
pub static CHUNK_SIZE: u64 = 33554432;

pub mod app_error {
    use std::error::Error;
    use std::io;
    use rusqlite;
    use std::fmt;

    pub type Result<T> = std::result::Result<T, AppError>;

    #[derive(Debug)]
    pub enum AppError {
        Io(io::Error),
        Db(rusqlite::Error),
    }

    impl fmt::Display for AppError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                AppError::Io(err) => write!(f, "I/O failure: {}", err),
                AppError::Db(err) => write!(f, "Database failure: {}", err),
            }
        }
    }

    impl Error for AppError {
        fn source(&self) -> Option<&(dyn Error + 'static)> {        
            match self {
                AppError::Io(err) => Some(err),
                AppError::Db(err) => Some(err),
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

}

pub fn get_power_of_two (num: u64) -> u64 {
    get_pw_two_helper(num, 1)
}

fn get_pw_two_helper (num: u64, curr_power_of_two: u64) -> u64 {
    if curr_power_of_two >= num {
        return curr_power_of_two;
    }
    return get_pw_two_helper(num, curr_power_of_two * 2)
}

pub mod file_chunker {
    use std::path::{PathBuf};
    use std::io::{BufReader, Error, ErrorKind, Read, Seek, SeekFrom, Write};
    use std::fs::{File};

    use blake3::{Hasher};
    use hex::encode;

    use crate::{metadata::{Metadata, MerkleTree, Segment}, static_helper::CHUNK_SIZE};


    fn read_write_segment <R: Read> (
        read_buffer: &mut [u8], 
        reader: &mut R,
        metadata_hasher: &mut Hasher,
        offset: u64,
        mut path_directory: PathBuf,
        merkle_tree: &mut MerkleTree,
        segment_index: usize
    ) -> Result<Option<Segment>, Error> {

        // Reading the file byte by byte
        let mut total_read: usize = 0;
        while total_read < read_buffer.len() {
            match reader.read(&mut read_buffer[total_read..]) {
                Ok(0) => break,
                Ok(just_read) => total_read += just_read,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
        // Read nothing
        if total_read <= 0 { return Ok(None) }

        // Hash the segment to return checksum/segment_name
        let mut segment_hasher = Hasher::new();
        let segment_bytes = &read_buffer[..total_read];
        let resulting_hash = segment_hasher.update(segment_bytes).finalize();
        let hash_segment_name =  resulting_hash.to_hex().to_string();

        // Get the destination of the binary segment
        path_directory.push(&hash_segment_name);
        path_directory.set_extension("bin");
        
        // Create the segment
        if !path_directory.is_file() {
            let mut file: File = File::create(&path_directory)?;
            match file.write_all(&read_buffer[..total_read]) {
                Ok(()) => (), 
                Err(e) => return Err(e),
            }
        }

        metadata_hasher.update(segment_bytes);
        let segment_metadata = Segment::new(hash_segment_name, offset, total_read as u32, path_directory);
        merkle_tree.binary_array[merkle_tree.segment_start_at as usize + segment_index] = Some(*resulting_hash.as_bytes());
        Ok(Some(segment_metadata))
    }

    pub fn chunk_file (path_file: &PathBuf, path_directory: &PathBuf) -> Result<Option<Metadata>, Error> {
        let file: File = File::open(path_file)?;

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
            let Some(segment) = read_write_segment(&mut buffer, &mut reader, &mut metadata_hasher, offset, path_directory.clone(), &mut merkle_tree, i as usize)? else {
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
            return Err(Error::other("Cant retrieve segment hash to generate proof"));
        };

        let m: Metadata = Metadata::new(hash_file_name.clone(),offset, merkle_tree, path_directory.clone(), file_extension, segments);

        Ok(Some(m))
    }

    pub fn read_segments (segment_size: u64, segments: Vec<[u8; 32]>, segment_dir_path: &PathBuf, start_byte: u64, length: u64) -> Result<Vec<u8>, Error> {
        let mut buffer = vec![0u8; (length - start_byte) as usize];
        let mut curr_segment_file = segment_dir_path.clone();
        let mut offset = 0;
        
        for (index, hash) in segments.iter().enumerate() {
            curr_segment_file.push(encode(hash));
            curr_segment_file.set_extension("bin");

            let mut file = File::open(&curr_segment_file)?;
            
            if index == 0 {
                file.seek(SeekFrom::Start(start_byte % segment_size))?;
            }
            let mut reader = BufReader::new(file);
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
            curr_segment_file.pop();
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