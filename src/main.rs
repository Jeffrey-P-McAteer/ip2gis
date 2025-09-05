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
    #[arg(short, long, help = "First IP address")]
    from: IpAddr,

    #[arg(short, long, help = "Second IP address")]
    to: IpAddr,

    #[arg(short, long, help = "Output PNG file path")]
    output: PathBuf,

    #[arg(long, help = "Width of output image", default_value = "1920")]
    width: u32,

    #[arg(long, help = "Height of output image", default_value = "1080")]
    height: u32,
}

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::init();
    
    let args = Args::parse();
    
    log::info!("Starting IP2GIS mapping from {} to {}", args.from, args.to);
    
    // Initialize cache and download datasets
    let cache_dir = cache::get_cache_dir()?;
    datasets::ensure_datasets(&cache_dir).await?;
    
    // Get geolocation for both IPs
    let from_location = geolocation::lookup_ip(args.from, &cache_dir).await?;
    let to_location = geolocation::lookup_ip(args.to, &cache_dir).await?;
    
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
    ).await?;
    
    log::info!("Map generated successfully at: {:?}", args.output);
    
    Ok(())
}
