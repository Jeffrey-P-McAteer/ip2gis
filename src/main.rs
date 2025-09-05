mod cache;
mod datasets;
mod geolocation;
mod routing;
mod visualization;

use clap::Parser;
use anyhow::Result;
use std::net::IpAddr;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    #[arg(short, long, help = "First IP address (not required for --full-map)")]
    from: Option<IpAddr>,

    #[arg(short, long, help = "Second IP address (not required for --full-map)")]
    to: Option<IpAddr>,

    #[arg(short, long, help = "Output PNG file path")]
    output: PathBuf,

    #[arg(long, help = "Width of output image", default_value = "1920")]
    width: u32,

    #[arg(long, help = "Height of output image", default_value = "1080")]
    height: u32,

    #[arg(long, help = "Render all available cable infrastructure on the map")]
    full_map: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    
    let args = Args::parse();
    
    // Initialize cache and download datasets
    let cache_dir = cache::get_cache_dir()?;
    datasets::ensure_datasets(&cache_dir).await?;
    
    if args.full_map {
        // Full map mode - render all known network infrastructure
        log::info!("Starting IP2GIS full map mode");
        
        visualization::create_full_map(
            &args.output,
            args.width,
            args.height,
            &cache_dir,
        ).await?;
        
        log::info!("Full network map generated successfully at: {:?}", args.output);
    } else {
        // Normal mode - requires from and to IPs
        let from_ip = args.from.ok_or_else(|| anyhow::anyhow!("--from is required for normal mode (use --full-map for network overview)"))?;
        let to_ip = args.to.ok_or_else(|| anyhow::anyhow!("--to is required for normal mode (use --full-map for network overview)"))?;
        
        log::info!("Starting IP2GIS mapping from {} to {}", from_ip, to_ip);
        
        // Get geolocation for both IPs
        let from_location = geolocation::lookup_ip(from_ip, &cache_dir).await?;
        let to_location = geolocation::lookup_ip(to_ip, &cache_dir).await?;
        
        log::info!("From: {:?}, To: {:?}", from_location, to_location);
        
        // Find routing path
        let path = routing::find_path(&from_location, &to_location, &cache_dir).await?;
        
        // Generate visualization
        visualization::create_map(
            &from_location,
            &to_location,
            &path,
            &args.output,
            args.width,
            args.height,
            false, // full_map is false in normal mode
        ).await?;
        
        log::info!("Map generated successfully at: {:?}", args.output);
    }
    
    Ok(())
}
