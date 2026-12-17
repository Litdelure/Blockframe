// use std::collections::HashMap;
use std::path::{Path};
use std::io::{Error};
use rusqlite::{self, Connection};

use crate::{metadata::{Metadata, merkle_tree, Segment, Shard}, static_helper::{CHUNK_SIZE, app_error}};



#[allow(dead_code)]
pub struct Database {
    database: Connection,
}

#[allow(dead_code)]
impl Database {
    pub fn new (database: Connection) -> app_error::Result<Self> {

        let db = Self {
            database,
        };
        db.create_tables()?;
        Ok(db)
    }

    fn create_tables (&self) -> rusqlite::Result<()> {
        self.database.execute(
            "CREATE TABLE IF NOT EXISTS segments (
                segment_name TEXT PRIMARY KEY,
                offset INTEGER NOT NULL,
                length INTEGER NOT NULL,
                data_shard_num INTEGER NOT NULL,
                parity_shard_num INTEGER NOT NULL
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "CREATE TABLE IF NOT EXISTS shards (
                shard_name TEXT PRIMARY KEY,
                shard_path TEXT NOT NULL UNIQUE
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "CREATE TABLE IF NOT EXISTS segment_shard (
                segment_name TEXT NOT NULL,
                shard_name TEXT NOT NULL,
                shard_position INTEGER NOT NULL,
                PRIMARY KEY (segment_name, shard_position),
                FOREIGN KEY (segment_name) REFERENCES segments(segment_name) ON DELETE CASCADE
                FOREIGN KEY (shard_name) REFERENCES shards(shard_name) ON DELETE CASCADE
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "CREATE TABLE IF NOT EXISTS metadata (
                hash_file_name TEXT PRIMARY KEY,
                size INTEGER NOT NULL,
                merkle_tree BLOB NOT NULL,
                merkle_root BLOB NOT NULL,
                segment_size INTEGER NOT NULL,
                extension TEXT NOT NULL
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "CREATE TABLE IF NOT EXISTS file_segment (
                hash_file_name TEXT NOT NULL,
                segment_position INTEGER NOT NULL,
                segment_name TEXT NOT NULL,
                PRIMARY KEY (hash_file_name, segment_position),
                FOREIGN KEY (hash_file_name) REFERENCES metadata(hash_file_name) ON DELETE CASCADE
            ) STRICT;", 
            ()
        )?;

        self.database.execute(
            "CREATE TABLE IF NOT EXISTS file_path (
                stored_path TEXT NOT NULL PRIMARY KEY,
                hash_file_name TEXT NOT NULL,
                FOREIGN KEY (hash_file_name) REFERENCES metadata(hash_file_name)
            ) STRICT;", 
            ()
        )?;
        Ok(())
    }

    fn insert_segment_db (&self, s: &Segment) -> rusqlite::Result<()> {
        self.database.execute(
            "INSERT INTO segments (
                    segment_name,
                    offset,
                    length,
                    data_shard_num,
                    parity_shard_num
            ) VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT (segment_name) DO NOTHING;",
            (&s.hash_file_name, s.offset as i64, s.length as i64, s.data_shard_num as i64, s.parity_shard_num as i64)
        )?;
        Ok(())
    }

    fn insert_shard_db (&self, sh: &Shard) -> rusqlite::Result<()> {

        self.database.execute(
            "INSERT INTO shards (
                    shard_name,
                    shard_path
            ) VALUES (?1, ?2)
            ON CONFLICT (shard_name) DO NOTHING;",
            (&sh.shard_file_name, &sh.shard_path.to_string())
        )?;
        Ok(())
    }

    fn link_shard_segment_db (& mut self, s: &Segment) -> app_error::Result<()> {
        let tx = self.database.transaction()?;
        {
            let mut stmt = tx.prepare("
                INSERT INTO segment_shard (
                    segment_name,
                    shard_name,
                    shard_position
                ) VALUES (?1, ?2, ?3)
                ON CONFLICT (segment_name, shard_position) DO NOTHING
            ")?;
            for shard in &s.shards {
                stmt.execute((&s.hash_file_name, &shard.shard_file_name, shard.position as i64))?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn insert_metadata_db (&self, m: &Metadata) -> app_error::Result<()> {        
        self.database.execute(
            "INSERT INTO metadata (
                hash_file_name,
                size,
                merkle_tree,
                merkle_root,
                segment_size,
                extension
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT (hash_file_name) DO NOTHING;", 
            (&m.file_name, m.size as i64, &m.merkle_tree, m.merkle_root, CHUNK_SIZE as i64, &m.file_extension)
        )?;
        Ok(())
    }

    fn link_file_segment_db (&mut self, m: &Metadata) -> app_error::Result<()> {
        let tx = self.database.transaction()?;
        {
            let mut stmt = tx.prepare("
                INSERT INTO file_segment (
                    hash_file_name,
                    segment_position,
                    segment_name
                ) VALUES (?1, ?2, ?3)
                ON CONFLICT (hash_file_name, segment_position) DO NOTHING;
            ")?;

            for (index, segment ) in m.segments.iter().enumerate() {
                stmt.execute((&m.file_name, index as i64, &segment.hash_file_name))?;
            }
        }
        tx.commit()?;

        Ok(())
    }

    fn link_metadata_file_path_db (&self, m: &Metadata) -> app_error::Result<()> {
        self.database.execute("
            INSERT INTO file_path (
                stored_path,
                hash_file_name
            ) VALUES (?1, ?2)
            ON CONFLICT (stored_path) DO NOTHING;", 
            (m.stored_path.to_string(), &m.file_name))?;
        Ok(())
    }

    pub fn insert_file_db (&mut self, m: &Metadata) -> app_error::Result<()> {
        self.insert_metadata_db(m)?;
        for segment in m.segments.iter() {
            self.insert_segment_db(segment)?;
            for shard in segment.shards.iter() {
                self.insert_shard_db(shard)?;
            }
            self.link_shard_segment_db(segment)?;
        }
        self.link_file_segment_db(m)?;
        self.link_metadata_file_path_db(m)?;
        Ok(())
    }    


    fn get_segment_hashes <P: AsRef<Path>> (&self, source_file_path: P, start: usize, end_exclusive: usize) -> app_error::Result<Vec<[u8;32]>> {
        let Some(path_string) = source_file_path.as_ref().to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };
        
        let merkle_tree: Vec<u8> = self.get_metadata_file(path_string)?.merkle_tree;
        let segment_start_at = (merkle_tree.len()/32 - 1) / 2;
        let mut segment_hashes: Vec<[u8; 32]> = Vec::with_capacity(end_exclusive - start);
        for i in start..=end_exclusive {
            segment_hashes.push(merkle_tree::merkle_node(&merkle_tree, segment_start_at+ start + i)?.clone());
        }
        Ok(segment_hashes)
    }

    pub fn get_metadata_segments <P: AsRef<Path>> (&self, source_file_path: P, start_pos: usize, length: usize) -> app_error::Result<Vec<Segment>> {
        let Some(path_string) = source_file_path.as_ref().to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_segments_sql = "
            SELECT s.* FROM segments as s
            INNER JOIN file_segment as fs
            ON s.segment_name = fs.segment_name
            INNER JOIN metadata as m
            ON fs.hash_file_name = m.hash_file_name
            INNER JOIN file_path as fp
            ON fp.hash_file_name = m.hash_file_name
            WHERE stored_path = ?1
            AND fs.segment_position >= ?2
            AND fs.segment_position < ?3
            ORDER BY fs.segment_position
        ";

        let mut stmt = self.database.prepare(select_segments_sql)?;
    
        let segments_iter = stmt.query_map((path_string, start_pos as i64, length as i64), |row| Ok(
            Segment {
                hash_file_name: row.get(0)?,
                offset: row.get::<_, i64>(1)? as u64,
                length: row.get::<_, i64>(2)? as u64,
                shards: Vec::new(),
                data_shard_num: row.get::<_, i64>(3)? as u64,
                parity_shard_num: row.get::<_, i64>(4)? as u64
            }
        ))?;
        Ok(segments_iter.collect::<rusqlite::Result<Vec<Segment>>>()?)
    }

    pub fn get_metadata_file <P: AsRef<Path>> (&self, source_file_path: P) -> app_error::Result<Metadata> {
        let Some(path_string) = source_file_path.as_ref().to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };
        let select_metadata_sql = "SELECT m.*, stored_path FROM metadata as m INNER JOIN file_path as fp ON m.hash_file_name = fp.hash_file_name WHERE stored_path = :stored_path";
        let mut stmt = self.database.prepare(select_metadata_sql)?;
        let size= stmt.query_one(
            &[path_string],
            |row| Ok(Metadata {
                file_name: row.get(0)?, 
                size: row.get::<_, i64>(1)? as u64, 
                merkle_tree: row.get(2)?,
                merkle_root: row.get(3)?,
                segment_size: row.get::<_, i64>(4)? as u64,
                file_extension: row.get(5)?,
                stored_path: row.get(6)?, 
                segments: Vec::new()
            })
        )?;
        Ok(size)
    }

    pub fn get_metadata_shards <P: AsRef<Path>> (&self, source_file_path: P, start_pos: usize, length: usize) -> app_error::Result<Vec<Segment>> {
        let Some(path_string) = source_file_path.as_ref().to_str() else {
            return Err(app_error::AppError::Io(Error::other("Invalid path to segment directory")));
        };

        let select_segments_sql = "
            SELECT sh.*, ssh.shard_position, s.* 
            FROM shards AS sh
            INNER JOIN segment_shard AS ssh
            ON sh.shard_name = ssh.shard_name
            INNER JOIN segments as s
            ON ssh.segment_name = s.segment_name
            INNER JOIN file_segment as fs
            ON s.segment_name = fs.segment_name
            INNER JOIN metadata as m
            ON fs.hash_file_name = m.hash_file_name
            INNER JOIN file_path as fp
            ON fp.hash_file_name = m.hash_file_name
            WHERE stored_path = ?1
            AND fs.segment_position >= ?2
            AND fs.segment_position < ?3
            ORDER BY fs.segment_position, ssh.shard_position
        ";
        let mut stmt = self.database.prepare(select_segments_sql)?;
        let mut shard_iter = stmt.query((path_string, start_pos as i64, length as i64))?;

        let mut all_segments = Vec::new();
        let mut curr_segment: Option<Segment> = None;

        while let Some(row) = shard_iter.next()? {
            let row_hash = row.get(3)?;
            let row_offset = row.get::<_, i64>(4)? as u64;

            let curr_shard = Shard {
                shard_file_name: row.get(0)?,
                shard_path: row.get(1)?,
                position: row.get::<_, i64>(2)? as u64,
            };

            // Flush the previous segment if we moved to a new offset/position
            if let Some(seg) = &curr_segment {
                if seg.offset != row_offset {
                    all_segments.push(curr_segment.take().unwrap());
                }
            }

            // Initialize if None, or grab a mutable reference to the existing one
            let seg = curr_segment.get_or_insert_with(|| {
                let data_shards = row.get::<_, i64>(6).unwrap_or(0) as u64;
                let parity_shards = row.get::<_, i64>(7).unwrap_or(0) as u64;
                let total_shards = (data_shards + parity_shards) as usize;

                Segment {
                    hash_file_name: row_hash,
                    offset: row_offset,
                    length: row.get::<_, i64>(5).unwrap_or(0) as u64,
                    shards: Vec::with_capacity(total_shards),
                    data_shard_num: data_shards,
                    parity_shard_num: parity_shards,
                }
            });

            
            seg.shards.push(curr_shard);
        }

        // Flush the final segment
        if let Some(seg) = curr_segment.take() {
            all_segments.push(seg);
        }

        Ok(all_segments)
    }

}