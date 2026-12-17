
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
