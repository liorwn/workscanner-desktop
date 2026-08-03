use rusqlite::{Connection, OpenFlags, Result};
use std::path::Path;

/// Copy chat.db + WAL + SHM to a temp dir, then open read-only with immutable=1.
/// This eliminates "database is locked" errors while Messages.app writes concurrently.
pub fn open_safely(src: &Path) -> Result<Connection> {
    let tmp = std::env::temp_dir().join(format!("workscanner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp).map_err(|e| rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR),
        Some(e.to_string()),
    ))?;

    // Copy main db + WAL + SHM if they exist
    for suffix in ["", "-wal", "-shm"] {
        let name = src.file_name().unwrap().to_string_lossy();
        let from = src.with_file_name(format!("{}{}", name, suffix));
        if from.exists() {
            let dest = tmp.join(format!("{}{}", name, suffix));
            std::fs::copy(&from, &dest).map_err(|e| rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_IOERR),
                Some(e.to_string()),
            ))?;
        }
    }

    let db_path = tmp.join(src.file_name().unwrap());
    let uri = format!("file:{}?mode=ro&immutable=1", db_path.display());
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
}
