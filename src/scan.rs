//! Finding the images in a directory tree.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// Extensions this tool will open.
pub const SUPPORTED: [&str; 7] = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp"];

/// Whether a path looks like an image this tool can read.
#[must_use]
pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SUPPORTED.contains(&ext.to_ascii_lowercase().as_str()))
}

/// Every image under `root`, sorted, so a run is reproducible.
///
/// # Errors
///
/// Returns an error when the directory cannot be read.
pub fn images(root: &Path) -> Result<Vec<PathBuf>> {
    if root.is_file() {
        return Ok(if is_image(root) {
            vec![root.to_path_buf()]
        } else {
            Vec::new()
        });
    }
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(root).follow_links(false) {
        let entry = entry.with_context(|| format!("walking {}", root.display()))?;
        if entry.file_type().is_file() && is_image(entry.path()) {
            found.push(entry.path().to_path_buf());
        }
    }
    found.sort();
    Ok(found)
}
