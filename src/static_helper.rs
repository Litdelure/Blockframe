// use std::error;
use std::error::Error;
use std::io;
use rusqlite;
use std::fmt;

// pub static CHUNK_SIZE: u64 = 33554432;
pub static CHUNK_SIZE: u64 = 12000;


// type Result<T> = std::result::Result<T, AppError>;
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




pub fn get_power_of_two (num: u64) -> u64 {
    get_pw_two_helper(num, 1)
}

fn get_pw_two_helper (num: u64, curr_power_of_two: u64) -> u64 {
    if curr_power_of_two >= num {
        return curr_power_of_two;
    }
    return get_pw_two_helper(num, curr_power_of_two * 2)
}