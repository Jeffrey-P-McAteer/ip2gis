use anyhow::Result;
use std::path::PathBuf;

pub fn get_cache_dir() -> Result<PathBuf> {
    let cache_dir = dirs::cache_dir()
        .ok_or_else(|| anyhow::anyhow!("Unable to determine cache directory"))?
        .join("ip2gis");
    
    if !cache_dir.exists() {
        std::fs::create_dir_all(&cache_dir)?;
        log::info!("Created cache directory: {:?}", cache_dir);
    }
    
    Ok(cache_dir)
}

pub fn get_data_file_path(cache_dir: &PathBuf, filename: &str) -> PathBuf {
    cache_dir.join(filename)
}