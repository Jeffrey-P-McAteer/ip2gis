use anyhow::{Result, Context};
use reqwest;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use tokio::fs;

pub async fn ensure_datasets(cache_dir: &PathBuf) -> Result<()> {
    log::info!("Checking and downloading required datasets...");
    
    // Download MaxMind GeoLite2 City database (requires manual download with account)
    let geolite_path = cache_dir.join("GeoLite2-City.mmdb");
    if !geolite_path.exists() {
        log::warn!(
            "GeoLite2-City.mmdb not found in cache directory: {:?}. 
            Please download it manually from MaxMind and place it there.",
            geolite_path
        );
        
        // For now, we'll create a placeholder that indicates the file is needed
        let placeholder_content = "# MaxMind GeoLite2-City Database Required
            
This file is a placeholder. To use IP geolocation, you need to:

1. Sign up for a free MaxMind account at: https://dev.maxmind.com/geoip/geoip2/geolite2/
2. Download the GeoLite2-City.mmdb file
3. Place it in this directory with the name 'GeoLite2-City.mmdb'

The tool will automatically detect and use it when available.";
        
        fs::write(&cache_dir.join("README_GEOLITE2.txt"), placeholder_content).await?;
    }
    
    // Download submarine cables data from ArcGIS OpenData
    download_submarine_cables(cache_dir).await?;
    
    // Download terrestrial fiber data from AfTerFibre
    download_terrestrial_cables(cache_dir).await?;
    
    // Download world borders for map visualization
    download_world_borders(cache_dir).await?;
    
    Ok(())
}

async fn download_submarine_cables(cache_dir: &PathBuf) -> Result<()> {
    let cable_file = cache_dir.join("submarine_cables.kml");
    if cable_file.exists() {
        log::info!("Submarine cables data already exists");
        return Ok(());
    }
    
    log::info!("Downloading submarine cables data...");
    let url = "https://opendata.arcgis.com/datasets/c12642b516bc4ee5bc9e89870ab14089_2.kml";
    
    let response = reqwest::get(url)
        .await
        .context("Failed to download submarine cables data")?;
    
    let content = response.bytes()
        .await
        .context("Failed to read submarine cables data")?;
    
    let mut file = File::create(&cable_file)
        .context("Failed to create submarine cables file")?;
    file.write_all(&content)
        .context("Failed to write submarine cables data")?;
    
    log::info!("Downloaded submarine cables data to {:?}", cable_file);
    Ok(())
}

async fn download_terrestrial_cables(cache_dir: &PathBuf) -> Result<()> {
    let cable_file = cache_dir.join("terrestrial_cables.geojson");
    if cable_file.exists() {
        log::info!("Terrestrial cables data already exists");
        return Ok(());
    }
    
    log::info!("Downloading terrestrial cables data...");
    
    // Download AfTerFibre data (Africa focus)
    let url = "https://afterfibre.nsrc.org/data/afterfibre.geojson";
    
    match reqwest::get(url).await {
        Ok(response) => {
            let content = response.bytes().await
                .context("Failed to read terrestrial cables data")?;
            
            let mut file = File::create(&cable_file)
                .context("Failed to create terrestrial cables file")?;
            file.write_all(&content)
                .context("Failed to write terrestrial cables data")?;
            
            log::info!("Downloaded terrestrial cables data to {:?}", cable_file);
        },
        Err(_) => {
            log::warn!("Could not download AfTerFibre data, creating placeholder");
            let placeholder = r#"{"type":"FeatureCollection","features":[]}"#;
            fs::write(&cable_file, placeholder).await?;
        }
    }
    
    Ok(())
}

async fn download_world_borders(cache_dir: &PathBuf) -> Result<()> {
    let borders_file = cache_dir.join("world_borders.geojson");
    if borders_file.exists() {
        log::info!("World borders data already exists");
        return Ok(());
    }
    
    log::info!("Downloading world borders data...");
    
    // Use Natural Earth data for world borders
    let url = "https://raw.githubusercontent.com/holtzy/D3-graph-gallery/master/DATA/world.geojson";
    
    match reqwest::get(url).await {
        Ok(response) => {
            let content = response.bytes().await
                .context("Failed to read world borders data")?;
            
            let mut file = File::create(&borders_file)
                .context("Failed to create world borders file")?;
            file.write_all(&content)
                .context("Failed to write world borders data")?;
            
            log::info!("Downloaded world borders data to {:?}", borders_file);
        },
        Err(_) => {
            log::warn!("Could not download world borders, creating minimal placeholder");
            let placeholder = r#"{"type":"FeatureCollection","features":[]}"#;
            fs::write(&borders_file, placeholder).await?;
        }
    }
    
    Ok(())
}