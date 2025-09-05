# IP2GIS - IP-to-GIS Mapping Tool with Network Cable Path Visualization

A Rust-based command-line tool that maps IP addresses to geographic locations and visualizes network routing paths, including submarine cables and terrestrial fiber infrastructure.

## Features

- **IP Geolocation**: Resolve IP addresses to geographic coordinates using MaxMind GeoLite2 database or fallback web services
- **Cable Infrastructure Mapping**: Download and analyze submarine and terrestrial cable datasets
- **Route Visualization**: Generate high-resolution PNG maps showing network paths between IP addresses
- **Waypoint Labeling**: Identify intermediate routing points and cable segments
- **Multiple Data Sources**: Integrates with public datasets for comprehensive coverage
- **Caching System**: Efficiently cache downloaded datasets using the `dirs` crate

## Installation

### Prerequisites

- Rust (latest stable version)
- Internet connection for downloading datasets

### Build from Source

```bash
git clone <repository>
cd ip2gis
cargo build --release
```

## Usage

### Basic Usage

```bash
cargo run -- --from <IP1> --to <IP2> --output <output.png>
```

### Examples

```bash
# Map route between Google DNS and Cloudflare DNS
cargo run -- --from 8.8.8.8 --to 1.1.1.1 --output route_map.png

# Generate high-resolution map (4K)
cargo run -- --from 208.67.222.222 --to 208.67.220.220 --output route_4k.png --width 3840 --height 2160

# Enable detailed logging
RUST_LOG=info cargo run -- --from 8.8.8.8 --to 1.1.1.1 --output route_map.png
```

### Command Line Options

- `--from <IP>`: Source IP address (required)
- `--to <IP>`: Destination IP address (required) 
- `--output <FILE>`: Output PNG file path (required)
- `--width <WIDTH>`: Image width in pixels (default: 1920)
- `--height <HEIGHT>`: Image height in pixels (default: 1080)

## Data Sources

### IP Geolocation

- **Primary**: MaxMind GeoLite2 City Database (requires free account)
- **Fallback**: ip-api.com public API

### Network Infrastructure

- **Submarine Cables**: ArcGIS OpenData submarine cable dataset (KML format)
- **Terrestrial Cables**: AfTerFibre project data for African fiber networks (GeoJSON)
- **World Borders**: Natural Earth world boundaries data

### Setting up MaxMind GeoLite2 (Recommended)

1. Sign up for a free account at [MaxMind](https://dev.maxmind.com/geoip/geoip2/geolite2/)
2. Download the GeoLite2-City.mmdb file
3. Place it in your cache directory: `~/.cache/ip2gis/GeoLite2-City.mmdb`

Without this database, the tool will use the fallback web API with rate limits.

## Architecture

```
ip2gis/
├── src/
│   ├── main.rs          # CLI interface and main application logic
│   ├── cache.rs         # Cache directory management
│   ├── datasets.rs      # Dataset downloading and management
│   ├── geolocation.rs   # IP address geolocation resolution
│   ├── routing.rs       # Path finding and cable analysis
│   └── visualization.rs # Map generation and PNG output
├── Cargo.toml          # Dependencies and project configuration
└── README.md           # This file
```

## Key Dependencies

- **tokio**: Async runtime for concurrent network operations
- **reqwest**: HTTP client for dataset downloads  
- **maxminddb**: MaxMind database reader for IP geolocation
- **plotters**: 2D plotting library for map visualization
- **geo/geojson**: Geospatial data processing
- **kml**: KML file parsing for submarine cable data
- **dirs**: Cross-platform directory management
- **clap**: Command-line argument parsing

## Output

The tool generates high-resolution PNG maps showing:

- **Source and destination points**: Clearly marked with IP addresses and city names
- **Direct routing path**: Line connecting the two locations
- **Waypoints**: Intermediate routing points (when cable segments are traversed)
- **Distance information**: Total distance and segment details
- **Map grid**: Coordinate reference grid for geographic context
- **Legend**: Color-coded information about different path types

### Path Types

- 🔵 **Submarine cables**: Cross-oceanic underwater fiber connections
- 🟢 **Terrestrial cables**: Land-based fiber optic infrastructure  
- ⚫ **Unknown/Direct**: Simplified direct routing when specific infrastructure data unavailable

## Routing Algorithm

The current implementation uses a simplified routing approach:

1. **Distance Analysis**: Routes >1000km likely require submarine cables
2. **Cable Matching**: Finds nearest cable infrastructure for long-distance routes
3. **Waypoint Generation**: Creates intermediate points for multi-segment paths
4. **Distance Calculation**: Uses Haversine formula for accurate geographic distances

*Note: This is a simplified model. Real internet routing is much more complex and depends on BGP policies, peering agreements, and traffic engineering.*

## Data Storage

All datasets are cached in your system's cache directory:
- **Linux/macOS**: `~/.cache/ip2gis/`
- **Windows**: `%APPDATA%/ip2gis/`

Files include:
- `GeoLite2-City.mmdb` - IP geolocation database (user provided)
- `submarine_cables.kml` - Submarine cable infrastructure 
- `terrestrial_cables.geojson` - Terrestrial fiber data
- `world_borders.geojson` - World country boundaries
- `README_GEOLITE2.txt` - Instructions for GeoLite2 setup

## Limitations

- **Routing Accuracy**: Simplified routing model vs. actual internet infrastructure
- **Data Coverage**: Terrestrial cable data primarily covers Africa (AfTerFibre)
- **Rate Limits**: Fallback geolocation API has usage limits
- **Static Data**: Cable datasets may not reflect latest infrastructure changes

## Future Enhancements

- **Advanced Routing**: Implement graph-based pathfinding with actual peering data
- **More Data Sources**: Integrate additional regional cable databases
- **Interactive Maps**: Web-based interactive visualization
- **BGP Integration**: Real routing table analysis
- **Performance Metrics**: Latency and bandwidth estimates
- **Time-based Analysis**: Historical routing changes

## License

This project is licensed under MIT OR Apache-2.0 license.

## Contributing

Contributions are welcome! Areas for improvement:
- Additional data source integrations
- Enhanced routing algorithms
- Better visualization features
- Performance optimizations
- Documentation improvements

## Disclaimer

This tool is for educational and research purposes. Network routing visualization is simplified and may not represent actual internet traffic paths. Use responsibly and respect rate limits of external APIs.