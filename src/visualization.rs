use anyhow::Result;
use image::{ImageBuffer, RgbImage, Rgb};
use geo::Point;
use geojson::GeoJson;
use std::fs;
use std::path::PathBuf;
use rusttype::{Font, Scale, point};
use imageproc::drawing::{draw_text_mut, draw_line_segment_mut};
use findfont::find;

use crate::geolocation::Location;
use crate::routing::{RoutingPath, CableType, Cable};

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
const LABEL_TEXT_COLOR: Rgb<u8> = Rgb([255, 255, 255]); // White
const LABEL_LINE_COLOR: Rgb<u8> = Rgb([200, 200, 200]); // Light Gray
const LABEL_BG_COLOR: Rgb<u8> = Rgb([0, 0, 0]);         // Black background

// Label types for different positioning strategies
#[derive(Clone, Copy)]
enum LabelType {
    IPAddress,
    CableLine,
}

pub async fn create_map(
    from: &Location,
    to: &Location,
    path: &RoutingPath,
    output_path: &PathBuf,
    width: u32,
    height: u32,
    full_map: bool,
) -> Result<()> {
    log::info!("Creating world map visualization: {}x{}", width, height);
    
    // Create base world map
    let mut img = create_world_map(width, height).await?;
    
    // Draw cable infrastructure
    draw_cable_network(&mut img, width, height, full_map).await?;
    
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
    
    // Draw labels for IP addresses and cables
    draw_ip_labels(&mut img, from, to, width, height)?;
    draw_cable_labels(&mut img, path, width, height)?;
    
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

// Create a comprehensive map showing all known network infrastructure
pub async fn create_full_map(
    output_path: &PathBuf,
    width: u32,
    height: u32,
    cache_dir: &PathBuf,
) -> Result<()> {
    log::info!("Creating full network infrastructure map: {}x{}", width, height);
    
    // Create base world map
    let mut img = create_world_map(width, height).await?;
    
    // Parse and render ALL submarine cables from KML dataset
    let submarine_count = render_all_submarine_cables(&mut img, cache_dir, width, height).await?;
    log::info!("Rendered {} submarine cable features", submarine_count);
    
    // Parse and render ALL terrestrial cables from GeoJSON dataset  
    let terrestrial_count = render_all_terrestrial_cables(&mut img, cache_dir, width, height).await?;
    log::info!("Rendered {} terrestrial cable features", terrestrial_count);
    
    // Also render synthetic cables for reference
    let synthetic_count = render_synthetic_cables(&mut img, cache_dir, width, height).await?;
    log::info!("Rendered {} synthetic cable routes", synthetic_count);
    
    // Save the image
    img.save(output_path)?;
    log::info!("Full network map saved successfully to: {:?}", output_path);
    log::info!("Total rendered: {} submarine + {} terrestrial + {} synthetic cables", 
               submarine_count, terrestrial_count, synthetic_count);
    
    Ok(())
}

async fn draw_cable_network(img: &mut RgbImage, width: u32, height: u32, full_map: bool) -> Result<()> {
    let cache_dir = crate::cache::get_cache_dir()?;
    
    if full_map {
        log::info!("Drawing complete cable infrastructure (--full-map mode)");
        
        // Draw all available submarine cables
        let submarine_file = cache_dir.join("submarine_cables.kml");
        if submarine_file.exists() {
            log::info!("Loading and drawing submarine cables from KML");
            let content = fs::read_to_string(&submarine_file)?;
            if let Ok(kml) = content.parse::<kml::Kml>() {
                render_kml_comprehensive(img, &kml, &CABLE_SUBMARINE, width, height)?;
            }
        }
        
        // Draw all available terrestrial cables
        let terrestrial_file = cache_dir.join("terrestrial_cables.geojson");
        if terrestrial_file.exists() {
            log::info!("Loading and drawing terrestrial cables from GeoJSON");
            let content = fs::read_to_string(&terrestrial_file)?;
            if let Ok(geojson) = content.parse::<GeoJson>() {
                draw_cable_geojson(img, &geojson, &CABLE_TERRESTRIAL, width, height)?;
            }
        }
        
        // Also draw the synthetic cables for coverage in areas without real data
        draw_synthetic_cables(img, width, height).await?;
    } else {
        // Normal mode - only draw minimal cable infrastructure
        log::info!("Drawing minimal cable infrastructure (normal mode)");
        
        // Draw terrestrial cables if available
        let terrestrial_file = cache_dir.join("terrestrial_cables.geojson");
        if terrestrial_file.exists() {
            let content = fs::read_to_string(&terrestrial_file)?;
            if let Ok(geojson) = content.parse::<GeoJson>() {
                draw_cable_geojson(img, &geojson, &CABLE_TERRESTRIAL, width, height)?;
            }
        }
    }
    
    Ok(())
}

// Render ALL submarine cables from real-world GeoJSON dataset
async fn render_all_submarine_cables(img: &mut RgbImage, cache_dir: &PathBuf, width: u32, height: u32) -> Result<u32> {
    let submarine_file = cache_dir.join("submarine_cables.geojson");
    let mut cable_count = 0;
    
    if submarine_file.exists() {
        log::info!("Parsing real submarine cables GeoJSON dataset: {:?}", submarine_file);
        let content = fs::read_to_string(&submarine_file)?;
        
        if let Ok(geojson) = content.parse::<GeoJson>() {
            cable_count = render_geojson_comprehensive(img, &geojson, &CABLE_SUBMARINE, width, height)?;
            log::info!("Successfully rendered {} submarine cable features from real dataset", cable_count);
        } else {
            log::warn!("Failed to parse submarine cables GeoJSON file");
        }
    } else {
        log::warn!("Submarine cables GeoJSON file not found: {:?}", submarine_file);
    }
    
    Ok(cable_count)
}

// Render ALL terrestrial cables from GeoJSON dataset with comprehensive parsing
async fn render_all_terrestrial_cables(img: &mut RgbImage, cache_dir: &PathBuf, width: u32, height: u32) -> Result<u32> {
    let terrestrial_file = cache_dir.join("terrestrial_cables.geojson");
    let mut cable_count = 0;
    
    if terrestrial_file.exists() {
        log::info!("Parsing terrestrial cables GeoJSON dataset: {:?}", terrestrial_file);
        let content = fs::read_to_string(&terrestrial_file)?;
        
        if let Ok(geojson) = content.parse::<GeoJson>() {
            cable_count = render_geojson_comprehensive(img, &geojson, &CABLE_TERRESTRIAL, width, height)?;
        } else {
            log::warn!("Failed to parse terrestrial cables GeoJSON file");
        }
    } else {
        log::warn!("Terrestrial cables GeoJSON file not found: {:?}", terrestrial_file);
    }
    
    Ok(cable_count)
}

// Render synthetic cables for reference
async fn render_synthetic_cables(img: &mut RgbImage, cache_dir: &PathBuf, width: u32, height: u32) -> Result<u32> {
    let cables = crate::routing::load_all_cables(cache_dir).await?;
    let mut cable_count = 0;
    
    for cable in &cables {
        // Draw cable path
        for window in cable.path.windows(2) {
            let from_point = &window[0];
            let to_point = &window[1];
            
            draw_thick_line_with_dateline_handling(
                img,
                from_point.x(),
                from_point.y(),
                to_point.x(),
                to_point.y(),
                &CABLE_SUBMARINE,
                2,
                width,
                height
            );
        }
        
        // Draw waypoints
        for point in &cable.path {
            let (x, y) = lonlat_to_pixel(point.x(), point.y(), width, height);
            draw_waypoint_marker(img, x, y, &CABLE_SUBMARINE, width, height);
        }
        
        cable_count += 1;
    }
    
    Ok(cable_count)
}

// Draw a waypoint marker (small filled circle)
fn draw_waypoint_marker(img: &mut RgbImage, x: u32, y: u32, color: &Rgb<u8>, width: u32, height: u32) {
    let radius = 2;
    
    for dy in 0..=(radius * 2) {
        for dx in 0..=(radius * 2) {
            let px = x.saturating_sub(radius).saturating_add(dx);
            let py = y.saturating_sub(radius).saturating_add(dy);
            
            if px < width && py < height {
                let dist_sq = ((dx as i32 - radius as i32).pow(2) + (dy as i32 - radius as i32).pow(2)) as f32;
                if dist_sq <= (radius as f32).powi(2) {
                    img.put_pixel(px, py, *color);
                }
            }
        }
    }
}

// Comprehensive KML parsing that counts and renders every feature
fn render_kml_comprehensive(img: &mut RgbImage, kml: &kml::Kml, color: &Rgb<u8>, width: u32, height: u32) -> Result<u32> {
    use kml::Kml;
    let mut feature_count = 0;
    
    fn process_kml_element(element: &Kml, img: &mut RgbImage, color: &Rgb<u8>, width: u32, height: u32, count: &mut u32) -> Result<()> {
        match element {
            Kml::KmlDocument(document) => {
                log::debug!("Processing KML document with {} elements", document.elements.len());
                for element in &document.elements {
                    process_kml_element(element, img, color, width, height, count)?;
                }
            },
            Kml::Folder { elements, .. } => {
                log::debug!("Processing KML folder with {} elements", elements.len());
                for element in elements {
                    process_kml_element(element, img, color, width, height, count)?;
                }
            },
            Kml::Placemark(placemark) => {
                if let Some(ref geometry) = placemark.geometry {
                    let rendered = render_kml_geometry_comprehensive(img, geometry, color, width, height)?;
                    if rendered > 0 {
                        *count += 1;
                        log::debug!("Rendered placemark: {}", placemark.name.as_deref().unwrap_or("unnamed"));
                    }
                }
            },
            _ => {
                log::debug!("Skipping KML element: {:?}", std::mem::discriminant(element));
            }
        }
        Ok(())
    }
    
    process_kml_element(kml, img, color, width, height, &mut feature_count)?;
    Ok(feature_count)
}

// Comprehensive KML geometry rendering with counting
fn render_kml_geometry_comprehensive(img: &mut RgbImage, geometry: &kml::types::Geometry, color: &Rgb<u8>, width: u32, height: u32) -> Result<u32> {
    let mut rendered_count = 0;
    
    match geometry {
        kml::types::Geometry::LineString(linestring) => {
            let coords: Vec<[f64; 2]> = linestring.coords.iter()
                .map(|coord| [coord.x, coord.y])
                .collect();
            if coords.len() >= 2 {
                render_coordinate_linestring_with_waypoints(img, &coords, color, width, height)?;
                rendered_count = 1;
            }
        },
        kml::types::Geometry::MultiGeometry(multi) => {
            for geom in &multi.geometries {
                rendered_count += render_kml_geometry_comprehensive(img, geom, color, width, height)?;
            }
        },
        kml::types::Geometry::Point(point) => {
            let (x, y) = lonlat_to_pixel(point.coord.x, point.coord.y, width, height);
            draw_waypoint_marker(img, x, y, color, width, height);
            rendered_count = 1;
        },
        kml::types::Geometry::Polygon(polygon) => {
            let coords: Vec<[f64; 2]> = polygon.outer.coords.iter()
                .map(|coord| [coord.x, coord.y])
                .collect();
            if coords.len() >= 2 {
                render_coordinate_linestring_with_waypoints(img, &coords, color, width, height)?;
                rendered_count = 1;
            }
        },
        _ => {
            log::debug!("Unhandled KML geometry type: {:?}", std::mem::discriminant(geometry));
        }
    }
    
    Ok(rendered_count)
}

// Draw a linestring from coordinate array with waypoints
fn render_coordinate_linestring_with_waypoints(img: &mut RgbImage, coords: &[[f64; 2]], color: &Rgb<u8>, width: u32, height: u32) -> Result<()> {
    // Draw the line segments
    for window in coords.windows(2) {
        let lon1 = window[0][0];
        let lat1 = window[0][1];
        let lon2 = window[1][0];
        let lat2 = window[1][1];
        
        draw_line_with_dateline_handling(img, lon1, lat1, lon2, lat2, color, width, height);
    }
    
    // Draw waypoint markers at each coordinate
    for coord in coords {
        let (x, y) = lonlat_to_pixel(coord[0], coord[1], width, height);
        draw_waypoint_marker(img, x, y, color, width, height);
    }
    
    Ok(())
}

// Comprehensive GeoJSON parsing that counts and renders every feature
fn render_geojson_comprehensive(img: &mut RgbImage, geojson: &GeoJson, color: &Rgb<u8>, width: u32, height: u32) -> Result<u32> {
    let mut feature_count = 0;
    
    match geojson {
        GeoJson::FeatureCollection(fc) => {
            log::debug!("Processing GeoJSON FeatureCollection with {} features", fc.features.len());
            for (i, feature) in fc.features.iter().enumerate() {
                if let Some(ref geometry) = feature.geometry {
                    let rendered = render_geojson_geometry_comprehensive(img, &geometry.value, color, width, height)?;
                    if rendered > 0 {
                        feature_count += 1;
                        if i % 100 == 0 {
                            log::debug!("Processed {} features, rendered {} cables so far", i, feature_count);
                        }
                    }
                }
            }
        },
        GeoJson::Feature(feature) => {
            if let Some(ref geometry) = feature.geometry {
                let rendered = render_geojson_geometry_comprehensive(img, &geometry.value, color, width, height)?;
                if rendered > 0 {
                    feature_count = 1;
                }
            }
        },
        GeoJson::Geometry(geometry) => {
            let rendered = render_geojson_geometry_comprehensive(img, &geometry.value, color, width, height)?;
            if rendered > 0 {
                feature_count = 1;
            }
        }
    }
    
    Ok(feature_count)
}

// Comprehensive GeoJSON geometry rendering
fn render_geojson_geometry_comprehensive(img: &mut RgbImage, geometry: &geojson::Value, color: &Rgb<u8>, width: u32, height: u32) -> Result<u32> {
    let mut rendered_count = 0;
    
    match geometry {
        geojson::Value::LineString(coords) => {
            let coords_2d: Vec<[f64; 2]> = coords.iter()
                .map(|coord| [coord[0], coord[1]])
                .collect();
            if coords_2d.len() >= 2 {
                render_coordinate_linestring_with_waypoints(img, &coords_2d, color, width, height)?;
                rendered_count = 1;
            }
        },
        geojson::Value::MultiLineString(lines) => {
            for line in lines {
                let coords_2d: Vec<[f64; 2]> = line.iter()
                    .map(|coord| [coord[0], coord[1]])
                    .collect();
                if coords_2d.len() >= 2 {
                    render_coordinate_linestring_with_waypoints(img, &coords_2d, color, width, height)?;
                    rendered_count += 1;
                }
            }
        },
        geojson::Value::Point(coord) => {
            let (x, y) = lonlat_to_pixel(coord[0], coord[1], width, height);
            draw_waypoint_marker(img, x, y, color, width, height);
            rendered_count = 1;
        },
        geojson::Value::MultiPoint(points) => {
            for point in points {
                let (x, y) = lonlat_to_pixel(point[0], point[1], width, height);
                draw_waypoint_marker(img, x, y, color, width, height);
                rendered_count += 1;
            }
        },
        geojson::Value::Polygon(rings) => {
            if let Some(exterior_ring) = rings.first() {
                let coords_2d: Vec<[f64; 2]> = exterior_ring.iter()
                    .map(|coord| [coord[0], coord[1]])
                    .collect();
                if coords_2d.len() >= 2 {
                    render_coordinate_linestring_with_waypoints(img, &coords_2d, color, width, height)?;
                    rendered_count = 1;
                }
            }
        },
        geojson::Value::MultiPolygon(polygons) => {
            for polygon in polygons {
                if let Some(exterior_ring) = polygon.first() {
                    let coords_2d: Vec<[f64; 2]> = exterior_ring.iter()
                        .map(|coord| [coord[0], coord[1]])
                        .collect();
                    if coords_2d.len() >= 2 {
                        render_coordinate_linestring_with_waypoints(img, &coords_2d, color, width, height)?;
                        rendered_count += 1;
                    }
                }
            }
        },
        geojson::Value::GeometryCollection(geometries) => {
            for geom in geometries {
                rendered_count += render_geojson_geometry_comprehensive(img, &geom.value, color, width, height)?;
            }
        }
    }
    
    Ok(rendered_count)
}

// Draw synthetic cables for comprehensive coverage
async fn draw_synthetic_cables(img: &mut RgbImage, width: u32, height: u32) -> Result<()> {
    let cache_dir = crate::cache::get_cache_dir()?;
    
    // Load all synthetic cables from the routing system
    let cables = crate::routing::load_all_cables(&cache_dir).await?;
    
    for cable in &cables {
        // Draw cable path
        for window in cable.path.windows(2) {
            let from_point = &window[0];
            let to_point = &window[1];
            
            draw_line_with_dateline_handling(
                img,
                from_point.x(),
                from_point.y(),
                to_point.x(),
                to_point.y(),
                &CABLE_SUBMARINE,
                width,
                height
            );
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

// Draw labels for IP addresses with connecting lines
fn draw_ip_labels(img: &mut RgbImage, from: &Location, to: &Location, width: u32, height: u32) -> Result<()> {
    let font = load_arial_font()?;
    let font_scale = calculate_font_scale(width);
    
    // Draw source IP label
    let source_label = format!("{}", from.ip);
    draw_attached_label(
        img,
        &source_label,
        from.longitude,
        from.latitude,
        &font,
        font_scale,
        width,
        height,
        true,
        LabelType::IPAddress
    )?;
    
    // Draw destination IP label  
    let dest_label = format!("{}", to.ip);
    draw_attached_label(
        img,
        &dest_label,
        to.longitude,
        to.latitude,
        &font,
        font_scale,
        width,
        height,
        false,
        LabelType::IPAddress
    )?;
    
    Ok(())
}

// Draw labels for cable lines with connecting lines to cable centers
fn draw_cable_labels(img: &mut RgbImage, path: &RoutingPath, width: u32, height: u32) -> Result<()> {
    let font = load_arial_font()?;
    let font_scale = calculate_font_scale(width);
    
    // Draw labels for cable segments that have meaningful names (not generic waypoints)
    for segment in &path.path_segments {
        if let Some(ref cable_name) = segment.cable_name {
            // Only show labels for actual cable company names or specific cable identifiers
            // Skip generic waypoint labels
            if is_meaningful_cable_name(cable_name) {
                // Calculate midpoint of the cable segment  
                let mid_lon = (segment.from.x() + segment.to.x()) / 2.0;
                let mid_lat = (segment.from.y() + segment.to.y()) / 2.0;
                
                draw_attached_label(
                    img,
                    cable_name,
                    mid_lon,
                    mid_lat,
                    &font,
                    font_scale,
                    width,
                    height,
                    true,
                    LabelType::CableLine
                )?;
            }
        }
    }
    Ok(())
}

// Check if a cable name is meaningful and worth displaying
fn is_meaningful_cable_name(name: &str) -> bool {
    // Skip generic waypoint labels
    if name.contains("Cable Waypoint") || 
       name.contains("Waypoint") ||
       name.eq("Unknown Cable") ||
       name.is_empty() {
        return false;
    }
    
    // Show labels for specific cable identifiers, company names, or cable systems
    name.contains("TAT-") ||        // Trans-Atlantic cables (e.g., TAT-14)
    name.contains("TPC-") ||        // Trans-Pacific cables (e.g., TPC-5)
    name.contains("SEA-ME-WE") ||   // Southeast Asia–Middle East–Western Europe cable system
    name.contains("FLAG") ||        // Fiber-optic Link Around the Globe
    name.contains("Atlantic") ||    // Atlantic cable systems
    name.contains("Pacific") ||     // Pacific cable systems
    name.contains("Europe") ||      // European cable systems
    name.contains("Asia") ||        // Asian cable systems
    name.contains("Cable System") || // Generic cable system names
    name.contains("Submarine") ||   // Submarine cable names
    name.contains("Fiber") ||       // Fiber optic cables
    name.len() > 10                 // Assume longer names are specific cable identifiers
}

// Load Arial font from system
fn load_arial_font() -> Result<Font<'static>> {
    // Try direct path to known fonts first, then use findfont as fallback
    let font_path = if std::path::Path::new("/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf").exists() {
        Some("/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf".into())
    } else if std::path::Path::new("/usr/share/fonts/dejavu/DejaVuSans.ttf").exists() {
        Some("/usr/share/fonts/dejavu/DejaVuSans.ttf".into())
    } else if std::path::Path::new("/usr/share/fonts/liberation/LiberationSans-Regular.ttf").exists() {
        Some("/usr/share/fonts/liberation/LiberationSans-Regular.ttf".into())
    } else {
        // Fallback to findfont
        find("Arial")
            .or_else(|| find("arial"))
            .or_else(|| find("DejaVu Sans"))
            .or_else(|| find("DejaVu-Sans"))
            .or_else(|| find("dejavu-sans"))
            .or_else(|| find("Liberation Sans"))
            .or_else(|| find("liberation-sans"))
            .or_else(|| find("Helvetica"))
            .or_else(|| find("helvetica"))
            .or_else(|| find("Ubuntu"))
            .or_else(|| find("ubuntu"))
            .or_else(|| find("Noto Sans"))
            .or_else(|| find("noto-sans"))
            .or_else(|| find("Adwaita Sans"))
            .or_else(|| find("adwaita-sans"))
            .or_else(|| find("sans-serif"))
            .or_else(|| find("sans"))
    }.ok_or_else(|| anyhow::anyhow!("Could not find Arial or any suitable fallback font"))?;
    
    log::info!("Using font: {:?}", font_path);
    let font_data = std::fs::read(&font_path)?;
    let font = Font::try_from_vec(font_data)
        .ok_or_else(|| anyhow::anyhow!("Failed to parse font data"))?;
    
    Ok(font)
}

// Calculate font scale based on image width (22pt base for 1920px width)
fn calculate_font_scale(width: u32) -> Scale {
    let base_size = 22.0; // 22 point font
    let base_width = 1920.0;
    let scale_factor = width as f32 / base_width;
    let scaled_size = base_size * scale_factor;
    Scale::uniform(scaled_size)
}

// Draw a text label attached to map line centerlines
fn draw_attached_label(
    img: &mut RgbImage,
    text: &str,
    lon: f64,
    lat: f64,
    font: &Font,
    scale: Scale,
    width: u32,
    height: u32,
    offset_right: bool,
    label_type: LabelType,
) -> Result<()> {
    let (anchor_x, anchor_y) = lonlat_to_pixel(lon, lat, width, height);
    
    // Calculate text dimensions
    let v_metrics = font.v_metrics(scale);
    let glyphs: Vec<_> = font.layout(text, scale, point(0.0, v_metrics.ascent)).collect();
    let text_width = glyphs.iter()
        .rev()
        .map(|g| g.position().x + g.unpositioned().h_metrics().advance_width)
        .next()
        .unwrap_or(0.0) as u32;
    let text_height = (v_metrics.ascent - v_metrics.descent) as u32;
    
    // Calculate label position based on type and attachment to centerlines
    let (label_x, label_y, line_attach_x, line_attach_y) = match label_type {
        LabelType::IPAddress => {
            // For IP addresses, offset from the point with proper clearance
            let offset_distance = (40.0 * (width as f32 / 1920.0)) as u32;
            let label_x = if offset_right {
                (anchor_x + offset_distance).min(width.saturating_sub(text_width + 10))
            } else {
                anchor_x.saturating_sub(offset_distance + text_width).max(10)
            };
            let label_y = anchor_y.saturating_sub(text_height / 2).max(10);
            let line_attach_x = if offset_right { label_x } else { label_x + text_width };
            let line_attach_y = label_y + text_height / 2;
            (label_x, label_y, line_attach_x, line_attach_y)
        },
        LabelType::CableLine => {
            // For cable lines, position along the line centerline
            let offset_distance = (25.0 * (width as f32 / 1920.0)) as u32;
            let label_x = if offset_right {
                (anchor_x + offset_distance).min(width.saturating_sub(text_width + 10))
            } else {
                anchor_x.saturating_sub(offset_distance + text_width).max(10)
            };
            let label_y = anchor_y.saturating_sub(text_height / 2).max(10);
            let line_attach_x = if offset_right { label_x } else { label_x + text_width };
            let line_attach_y = label_y + text_height / 2;
            (label_x, label_y, line_attach_x, line_attach_y)
        }
    };
    
    // Draw connecting line to centerline
    draw_line_segment_mut(
        img,
        (anchor_x as f32, anchor_y as f32),
        (line_attach_x as f32, line_attach_y as f32),
        LABEL_LINE_COLOR
    );
    
    // Draw text background with proper padding
    let padding = (4.0 * (width as f32 / 1920.0)) as u32;
    draw_text_background(img, label_x, label_y, text_width + padding * 2, text_height + padding * 2);
    
    // Draw text
    draw_text_mut(
        img,
        LABEL_TEXT_COLOR,
        (label_x + padding) as i32,
        (label_y + padding) as i32,
        scale,
        font,
        text
    );
    
    Ok(())
}

// Draw a semi-transparent background for text labels
fn draw_text_background(img: &mut RgbImage, x: u32, y: u32, width: u32, height: u32) {
    for dy in 0..height {
        for dx in 0..width {
            let px = x + dx;
            let py = y + dy;
            if px < img.width() && py < img.height() {
                // Semi-transparent black background
                let current = img.get_pixel(px, py);
                let blended = Rgb([
                    (current[0] as u16 * 3 + LABEL_BG_COLOR[0] as u16) / 4,
                    (current[1] as u16 * 3 + LABEL_BG_COLOR[1] as u16) / 4,
                    (current[2] as u16 * 3 + LABEL_BG_COLOR[2] as u16) / 4,
                ].map(|v| v as u8));
                img.put_pixel(px, py, blended);
            }
        }
    }
}

