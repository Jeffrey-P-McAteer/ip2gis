use anyhow::Result;
use image::{ImageBuffer, RgbImage, Rgb};
use geo::Point;
use geojson::GeoJson;
use std::fs;
use std::path::PathBuf;

use crate::geolocation::Location;
use crate::routing::{RoutingPath, CableType};

// Map projection constants
const MAP_WIDTH: u32 = 3600;  // High resolution base
const MAP_HEIGHT: u32 = 1800;

// Colors
const OCEAN_COLOR: Rgb<u8> = Rgb([70, 130, 180]);    // Steel Blue
const LAND_COLOR: Rgb<u8> = Rgb([144, 238, 144]);    // Light Green
const BORDER_COLOR: Rgb<u8> = Rgb([105, 105, 105]);  // Dim Gray
const CABLE_SUBMARINE: Rgb<u8> = Rgb([0, 0, 255]);   // Blue
const CABLE_TERRESTRIAL: Rgb<u8> = Rgb([0, 128, 0]); // Green
const IP_SOURCE: Rgb<u8> = Rgb([255, 0, 0]);         // Red
const IP_DEST: Rgb<u8> = Rgb([255, 165, 0]);         // Orange
const WAYPOINT_COLOR: Rgb<u8> = Rgb([255, 255, 0]);  // Yellow

pub async fn create_map(
    from: &Location,
    to: &Location,
    path: &RoutingPath,
    output_path: &PathBuf,
    width: u32,
    height: u32,
) -> Result<()> {
    log::info!("Creating world map visualization: {}x{}", width, height);
    
    // Create base world map
    let mut img = create_world_map(width, height).await?;
    
    // Draw cable infrastructure
    draw_cable_network(&mut img, width, height).await?;
    
    // Draw the routing path
    draw_routing_path(&mut img, path, width, height)?;
    
    // Draw IP locations
    draw_ip_location(&mut img, from, &IP_SOURCE, width, height)?;
    draw_ip_location(&mut img, to, &IP_DEST, width, height)?;
    
    // Draw waypoints
    for waypoint in &path.waypoints {
        if waypoint.latitude != from.latitude && waypoint.latitude != to.latitude {
            draw_waypoint(&mut img, waypoint.longitude, waypoint.latitude, width, height)?;
        }
    }
    
    // Add map elements (scale, labels, etc.)
    add_map_legend(&mut img, from, to, path, width, height)?;
    
    // Save the image
    img.save(output_path)?;
    
    log::info!("Map saved successfully to: {:?}", output_path);
    Ok(())
}

async fn create_world_map(width: u32, height: u32) -> Result<RgbImage> {
    log::info!("Rendering world map base layer");
    
    // Create base ocean
    let mut img = ImageBuffer::from_pixel(width, height, OCEAN_COLOR);
    
    // Load and render world borders
    let cache_dir = crate::cache::get_cache_dir()?;
    let borders_file = cache_dir.join("world_borders.geojson");
    
    if borders_file.exists() {
        let content = fs::read_to_string(&borders_file)?;
        if let Ok(geojson) = content.parse::<GeoJson>() {
            render_world_borders(&mut img, &geojson, width, height)?;
        }
    }
    
    // Add graticule (lat/lon grid)
    draw_graticule(&mut img, width, height)?;
    
    Ok(img)
}

fn render_world_borders(img: &mut RgbImage, geojson: &GeoJson, width: u32, height: u32) -> Result<()> {
    match geojson {
        GeoJson::FeatureCollection(ref fc) => {
            for feature in &fc.features {
                if let Some(ref geometry) = feature.geometry {
                    render_geometry(img, geometry, width, height)?;
                }
            }
        },
        GeoJson::Feature(ref feature) => {
            if let Some(ref geometry) = feature.geometry {
                render_geometry(img, geometry, width, height)?;
            }
        },
        GeoJson::Geometry(ref geometry) => {
            render_geometry(img, geometry, width, height)?;
        }
    }
    Ok(())
}

fn render_geometry(img: &mut RgbImage, geometry: &geojson::Geometry, width: u32, height: u32) -> Result<()> {
    match &geometry.value {
        geojson::Value::Polygon(polygon) => {
            render_polygon(img, polygon, width, height)?;
        },
        geojson::Value::MultiPolygon(multipolygon) => {
            for polygon in multipolygon {
                render_polygon(img, polygon, width, height)?;
            }
        },
        geojson::Value::LineString(linestring) => {
            render_linestring(img, linestring, &BORDER_COLOR, width, height)?;
        },
        geojson::Value::MultiLineString(multilinestring) => {
            for linestring in multilinestring {
                render_linestring(img, linestring, &BORDER_COLOR, width, height)?;
            }
        },
        _ => {}
    }
    Ok(())
}

fn render_polygon(img: &mut RgbImage, polygon: &Vec<Vec<Vec<f64>>>, width: u32, height: u32) -> Result<()> {
    // Render filled polygon for land masses
    if let Some(exterior_ring) = polygon.first() {
        // Fill polygon with land color
        fill_polygon(img, exterior_ring, &LAND_COLOR, width, height)?;
        
        // Draw border
        render_linestring(img, exterior_ring, &BORDER_COLOR, width, height)?;
        
        // Handle holes (interior rings)
        for hole in polygon.iter().skip(1) {
            fill_polygon(img, hole, &OCEAN_COLOR, width, height)?; // Fill holes with ocean
        }
    }
    Ok(())
}

fn fill_polygon(img: &mut RgbImage, ring: &Vec<Vec<f64>>, color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    // Simple scanline polygon fill algorithm
    let coords: Vec<_> = ring.iter()
        .map(|coord| {
            let (x, y) = lonlat_to_pixel(coord[0], coord[1], width, height);
            (x as i32, y as i32)
        })
        .collect();
    
    if coords.len() < 3 {
        return Ok(());
    }
    
    // Find bounding box
    let min_y = coords.iter().map(|(_, y)| *y).min().unwrap_or(0).max(0) as u32;
    let max_y = coords.iter().map(|(_, y)| *y).max().unwrap_or(0).min(height as i32 - 1) as u32;
    
    // Scanline fill
    for y in min_y..=max_y {
        let mut intersections = Vec::new();
        
        // Find intersections with scanline
        for i in 0..coords.len() {
            let j = (i + 1) % coords.len();
            let (x1, y1) = coords[i];
            let (x2, y2) = coords[j];
            
            if (y1 <= y as i32 && (y as i32) < y2) || (y2 <= y as i32 && (y as i32) < y1) {
                let x_intersect = x1 + (y as i32 - y1) * (x2 - x1) / (y2 - y1);
                intersections.push(x_intersect);
            }
        }
        
        intersections.sort();
        
        // Fill between pairs of intersections
        for chunk in intersections.chunks(2) {
            if chunk.len() == 2 {
                let x_start = chunk[0].max(0) as u32;
                let x_end = chunk[1].min(width as i32 - 1) as u32;
                for x in x_start..=x_end {
                    img.put_pixel(x, y, *color);
                }
            }
        }
    }
    
    Ok(())
}

fn render_linestring(img: &mut RgbImage, linestring: &Vec<Vec<f64>>, color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    for window in linestring.windows(2) {
        let lon1 = window[0][0];
        let lat1 = window[0][1];
        let lon2 = window[1][0];
        let lat2 = window[1][1];
        
        draw_line_with_dateline_handling(img, lon1, lat1, lon2, lat2, color, width, height);
    }
    Ok(())
}

fn draw_line(img: &mut RgbImage, x1: u32, y1: u32, x2: u32, y2: u32, color: &Rgb<u8>, width: u32, height: u32) {
    // Bresenham's line algorithm
    let dx = (x2 as i32 - x1 as i32).abs();
    let dy = (y2 as i32 - y1 as i32).abs();
    let sx = if x1 < x2 { 1 } else { -1 };
    let sy = if y1 < y2 { 1 } else { -1 };
    let mut err = dx - dy;
    
    let mut x = x1 as i32;
    let mut y = y1 as i32;
    
    loop {
        if x >= 0 && x < width as i32 && y >= 0 && y < height as i32 {
            img.put_pixel(x as u32, y as u32, *color);
        }
        
        if x == x2 as i32 && y == y2 as i32 {
            break;
        }
        
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            x += sx;
        }
        if e2 < dx {
            err += dx;
            y += sy;
        }
    }
}

fn draw_graticule(img: &mut RgbImage, width: u32, height: u32) -> Result<()> {
    let grid_color = Rgb([180, 180, 180]); // Light gray
    
    // Draw longitude lines (meridians)
    for lon in (-180..=180).step_by(30) {
        for lat in (-90..90).step_by(1) {
            let (x1, y1) = lonlat_to_pixel(lon as f64, lat as f64, width, height);
            let (x2, y2) = lonlat_to_pixel(lon as f64, (lat + 1) as f64, width, height);
            draw_line(img, x1, y1, x2, y2, &grid_color, width, height);
        }
    }
    
    // Draw latitude lines (parallels)
    for lat in (-90..=90).step_by(30) {
        for lon in (-180..180).step_by(1) {
            let (x1, y1) = lonlat_to_pixel(lon as f64, lat as f64, width, height);
            let (x2, y2) = lonlat_to_pixel((lon + 1) as f64, lat as f64, width, height);
            draw_line(img, x1, y1, x2, y2, &grid_color, width, height);
        }
    }
    
    Ok(())
}

async fn draw_cable_network(img: &mut RgbImage, width: u32, height: u32) -> Result<()> {
    let cache_dir = crate::cache::get_cache_dir()?;
    
    // Draw submarine cables
    let submarine_file = cache_dir.join("submarine_cables.kml");
    if submarine_file.exists() {
        // Parse and draw submarine cables (implementation depends on actual KML structure)
        log::info!("Drawing submarine cables");
        // TODO: Parse KML and draw cables
    }
    
    // Draw terrestrial cables
    let terrestrial_file = cache_dir.join("terrestrial_cables.geojson");
    if terrestrial_file.exists() {
        let content = fs::read_to_string(&terrestrial_file)?;
        if let Ok(geojson) = content.parse::<GeoJson>() {
            draw_cable_geojson(img, &geojson, &CABLE_TERRESTRIAL, width, height)?;
        }
    }
    
    Ok(())
}

fn draw_cable_geojson(img: &mut RgbImage, geojson: &GeoJson, color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    match geojson {
        GeoJson::FeatureCollection(ref fc) => {
            for feature in &fc.features {
                if let Some(ref geometry) = feature.geometry {
                    draw_cable_geometry(img, geometry, color, width, height)?;
                }
            }
        },
        GeoJson::Feature(ref feature) => {
            if let Some(ref geometry) = feature.geometry {
                draw_cable_geometry(img, geometry, color, width, height)?;
            }
        },
        GeoJson::Geometry(ref geometry) => {
            draw_cable_geometry(img, geometry, color, width, height)?;
        }
    }
    Ok(())
}

fn draw_cable_geometry(img: &mut RgbImage, geometry: &geojson::Geometry, color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    match &geometry.value {
        geojson::Value::LineString(linestring) => {
            draw_thick_linestring(img, linestring, color, 2, width, height)?;
        },
        geojson::Value::MultiLineString(multilinestring) => {
            for linestring in multilinestring {
                draw_thick_linestring(img, linestring, color, 2, width, height)?;
            }
        },
        _ => {}
    }
    Ok(())
}

fn draw_thick_linestring(img: &mut RgbImage, linestring: &Vec<Vec<f64>>, color: &Rgb<u8>, thickness: u32, width: u32, height: u32) -> Result<()> {
    for window in linestring.windows(2) {
        let lon1 = window[0][0];
        let lat1 = window[0][1];
        let lon2 = window[1][0];
        let lat2 = window[1][1];
        
        draw_thick_line_with_dateline_handling(img, lon1, lat1, lon2, lat2, color, thickness, width, height);
    }
    Ok(())
}

fn draw_thick_line(img: &mut RgbImage, x1: u32, y1: u32, x2: u32, y2: u32, color: &Rgb<u8>, thickness: u32, width: u32, height: u32) {
    let offset = thickness as i32 / 2;
    
    for dx in -offset..=offset {
        for dy in -offset..=offset {
            let new_x1 = (x1 as i32 + dx).max(0).min(width as i32 - 1) as u32;
            let new_y1 = (y1 as i32 + dy).max(0).min(height as i32 - 1) as u32;
            let new_x2 = (x2 as i32 + dx).max(0).min(width as i32 - 1) as u32;
            let new_y2 = (y2 as i32 + dy).max(0).min(height as i32 - 1) as u32;
            
            if dx * dx + dy * dy <= offset * offset {
                draw_line(img, new_x1, new_y1, new_x2, new_y2, color, width, height);
            }
        }
    }
}

fn draw_routing_path(img: &mut RgbImage, path: &RoutingPath, width: u32, height: u32) -> Result<()> {
    log::info!("Drawing routing path with {} segments", path.path_segments.len());
    
    for segment in &path.path_segments {
        let color = match segment.cable_type {
            CableType::Submarine => CABLE_SUBMARINE,
            CableType::Terrestrial => CABLE_TERRESTRIAL,
            CableType::Unknown => Rgb([255, 255, 255]), // White for unknown
        };
        
        let lon1 = segment.from.x();
        let lat1 = segment.from.y();
        let lon2 = segment.to.x();
        let lat2 = segment.to.y();
        
        // Draw thick line for the route with dateline handling
        draw_thick_line_with_dateline_handling(img, lon1, lat1, lon2, lat2, &color, 3, width, height);
    }
    
    Ok(())
}

fn draw_ip_location(img: &mut RgbImage, location: &Location, color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    let (x, y) = lonlat_to_pixel(location.longitude, location.latitude, width, height);
    
    // Draw a circle marker
    draw_circle(img, x, y, 8, color, width, height);
    
    // Draw a smaller inner circle
    draw_circle(img, x, y, 4, &Rgb([255, 255, 255]), width, height);
    
    Ok(())
}

fn draw_waypoint(img: &mut RgbImage, lon: f64, lat: f64, width: u32, height: u32) -> Result<()> {
    let (x, y) = lonlat_to_pixel(lon, lat, width, height);
    
    // Draw a small square marker for waypoints
    draw_square(img, x, y, 6, &WAYPOINT_COLOR, width, height);
    
    Ok(())
}

fn draw_circle(img: &mut RgbImage, cx: u32, cy: u32, radius: u32, color: &Rgb<u8>, width: u32, height: u32) {
    let r = radius as i32;
    for dx in -r..=r {
        for dy in -r..=r {
            if dx * dx + dy * dy <= r * r {
                let x = cx as i32 + dx;
                let y = cy as i32 + dy;
                if x >= 0 && x < width as i32 && y >= 0 && y < height as i32 {
                    img.put_pixel(x as u32, y as u32, *color);
                }
            }
        }
    }
}

fn draw_square(img: &mut RgbImage, cx: u32, cy: u32, size: u32, color: &Rgb<u8>, width: u32, height: u32) {
    let half_size = size / 2;
    for x in (cx.saturating_sub(half_size))..=(cx + half_size).min(width - 1) {
        for y in (cy.saturating_sub(half_size))..=(cy + half_size).min(height - 1) {
            img.put_pixel(x, y, *color);
        }
    }
}

fn add_map_legend(img: &mut RgbImage, from: &Location, to: &Location, path: &RoutingPath, width: u32, height: u32) -> Result<()> {
    // Add title and statistics in the corner
    // This is simplified - in a real implementation you'd use a text rendering library
    
    // Add colored legend indicators
    let legend_x = 20;
    let legend_y = 20;
    
    // Source indicator
    draw_circle(img, legend_x, legend_y, 6, &IP_SOURCE, width, height);
    
    // Destination indicator  
    draw_circle(img, legend_x, legend_y + 20, 6, &IP_DEST, width, height);
    
    // Cable indicators
    draw_thick_line(img, legend_x, legend_y + 40, legend_x + 20, legend_y + 40, &CABLE_SUBMARINE, 2, width, height);
    draw_thick_line(img, legend_x, legend_y + 60, legend_x + 20, legend_y + 60, &CABLE_TERRESTRIAL, 2, width, height);
    
    Ok(())
}

// Convert longitude/latitude to pixel coordinates using Equirectangular projection
fn lonlat_to_pixel(lon: f64, lat: f64, width: u32, height: u32) -> (u32, u32) {
    // Equirectangular projection (simple cylindrical)
    let x = ((lon + 180.0) / 360.0 * width as f64).clamp(0.0, width as f64 - 1.0) as u32;
    let y = ((90.0 - lat) / 180.0 * height as f64).clamp(0.0, height as f64 - 1.0) as u32;
    (x, y)
}

// Convert pixel coordinates back to longitude/latitude
fn _pixel_to_lonlat(x: u32, y: u32, width: u32, height: u32) -> (f64, f64) {
    let lon = (x as f64 / width as f64) * 360.0 - 180.0;
    let lat = 90.0 - (y as f64 / height as f64) * 180.0;
    (lon, lat)
}

// Check if a line would create a visually incorrect long line across the map
fn needs_dateline_split(lon1: f64, lon2: f64) -> bool {
    // Only split if the line would span more than 300° on the map
    // This is much more conservative and avoids unnecessary splits
    let pixel_span = (lon1 - lon2).abs();
    pixel_span > 300.0
}

// Draw a line with simple dateline handling
fn draw_line_with_dateline_handling(
    img: &mut RgbImage, 
    lon1: f64, lat1: f64, 
    lon2: f64, lat2: f64, 
    color: &Rgb<u8>, 
    width: u32, 
    height: u32
) {
    // Calculate shortest distance considering world wrap
    let direct_diff = (lon2 - lon1).abs();
    let wrap_diff = 360.0 - direct_diff;
    
    if wrap_diff < direct_diff {
        // Shorter path crosses dateline - split at screen edges
        draw_shortest_path_across_dateline(img, lon1, lat1, lon2, lat2, color, width, height);
    } else {
        // Direct path is shorter - draw normally
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_line(img, x1, y1, x2, y2, color, width, height);
    }
}

// Draw a thick line with simple dateline handling
fn draw_thick_line_with_dateline_handling(
    img: &mut RgbImage, 
    lon1: f64, lat1: f64, 
    lon2: f64, lat2: f64, 
    color: &Rgb<u8>, 
    thickness: u32,
    width: u32, 
    height: u32
) {
    // Calculate shortest distance considering world wrap
    let direct_diff = (lon2 - lon1).abs();
    let wrap_diff = 360.0 - direct_diff;
    
    if wrap_diff < direct_diff {
        // Shorter path crosses dateline - split at screen edges
        draw_thick_shortest_path_across_dateline(img, lon1, lat1, lon2, lat2, color, thickness, width, height);
    } else {
        // Direct path is shorter - draw normally
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_thick_line(img, x1, y1, x2, y2, color, thickness, width, height);
    }
}

// Draw shortest path across dateline by splitting at screen edges
fn draw_shortest_path_across_dateline(
    img: &mut RgbImage, 
    lon1: f64, lat1: f64, 
    lon2: f64, lat2: f64, 
    color: &Rgb<u8>, 
    width: u32, 
    height: u32
) {
    // Determine which direction gives the shorter path
    if lon1 < lon2 {
        // lon2 is east of lon1, but shortest path goes west (lon1 -> -180, 180 -> lon2)
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x_left_edge, y_left_edge) = lonlat_to_pixel(-180.0, lat1, width, height);
        draw_line(img, x1, y1, x_left_edge, y_left_edge, color, width, height);
        
        let (x_right_edge, y_right_edge) = lonlat_to_pixel(180.0, lat2, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_line(img, x_right_edge, y_right_edge, x2, y2, color, width, height);
    } else {
        // lon1 is east of lon2, but shortest path goes east (lon1 -> 180, -180 -> lon2)
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x_right_edge, y_right_edge) = lonlat_to_pixel(180.0, lat1, width, height);
        draw_line(img, x1, y1, x_right_edge, y_right_edge, color, width, height);
        
        let (x_left_edge, y_left_edge) = lonlat_to_pixel(-180.0, lat2, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_line(img, x_left_edge, y_left_edge, x2, y2, color, width, height);
    }
}

// Draw thick shortest path across dateline by splitting at screen edges
fn draw_thick_shortest_path_across_dateline(
    img: &mut RgbImage, 
    lon1: f64, lat1: f64, 
    lon2: f64, lat2: f64, 
    color: &Rgb<u8>, 
    thickness: u32,
    width: u32, 
    height: u32
) {
    // Determine which direction gives the shorter path
    if lon1 < lon2 {
        // lon2 is east of lon1, but shortest path goes west (lon1 -> -180, 180 -> lon2)
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x_left_edge, y_left_edge) = lonlat_to_pixel(-180.0, lat1, width, height);
        draw_thick_line(img, x1, y1, x_left_edge, y_left_edge, color, thickness, width, height);
        
        let (x_right_edge, y_right_edge) = lonlat_to_pixel(180.0, lat2, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_thick_line(img, x_right_edge, y_right_edge, x2, y2, color, thickness, width, height);
    } else {
        // lon1 is east of lon2, but shortest path goes east (lon1 -> 180, -180 -> lon2)
        let (x1, y1) = lonlat_to_pixel(lon1, lat1, width, height);
        let (x_right_edge, y_right_edge) = lonlat_to_pixel(180.0, lat1, width, height);
        draw_thick_line(img, x1, y1, x_right_edge, y_right_edge, color, thickness, width, height);
        
        let (x_left_edge, y_left_edge) = lonlat_to_pixel(-180.0, lat2, width, height);
        let (x2, y2) = lonlat_to_pixel(lon2, lat2, width, height);
        draw_thick_line(img, x_left_edge, y_left_edge, x2, y2, color, thickness, width, height);
    }
}