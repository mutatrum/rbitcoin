//! Schema-29 `spend.pages` cleanup.
//!
//! A schema-29 body is adopted from `spent.body` by
//! [`crate::spend_delta::SpendPageLog::adopt_v29`]. Nothing reads the
//! `spend.pages` page log: no release wrote it. Open removes the leftover
//! commit first, durably, then the images.

use crate::error::StoreError;
use crate::file::fsync_parent_dir;
use std::path::Path;

pub const SPEND_PAGES_NAME: &str = "spend.pages";
pub const SPEND_PAGES_COMMIT_NAME: &str = "spend.pages.commit";

/// Remove the schema-29 files: the commit first, durably, then the images.
/// A crash in between leaves images with no commit, which this removes.
pub(crate) fn remove(dir: &Path) -> Result<(), StoreError> {
    let commit_path = dir.join(SPEND_PAGES_COMMIT_NAME);
    let mut removed = match std::fs::remove_file(&commit_path) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(StoreError::io(&commit_path, e)),
    };
    if removed {
        fsync_parent_dir(dir).map_err(|e| StoreError::io(dir, e))?;
    }
    let entries = std::fs::read_dir(dir).map_err(|e| StoreError::io(dir, e))?;
    for entry in entries {
        let entry = entry.map_err(|e| StoreError::io(dir, e))?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name == SPEND_PAGES_NAME || name.starts_with("spend.pages.") {
            std::fs::remove_file(entry.path()).map_err(|e| StoreError::io(entry.path(), e))?;
            removed = true;
        }
    }
    if removed {
        fsync_parent_dir(dir).map_err(|e| StoreError::io(dir, e))?;
    }
    Ok(())
}
