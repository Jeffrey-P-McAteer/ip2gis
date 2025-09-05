use anyhow::{Result, Context};
use geo::{Point, HaversineDistance};
use geojson::GeoJson;
use kml::Kml;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::geolocation::Location;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Waypoint {
    pub latitude: f64,
    pub longitude: f64,
    pub name: Option<String>,
    pub cable_type: CableType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CableType {
    Submarine,
    Terrestrial,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingPath {
    pub waypoints: Vec<Waypoint>,
    pub total_distance_km: f64,
    pub path_segments: Vec<PathSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathSegment {
    pub from: Point<f64>,
    pub to: Point<f64>,
    pub cable_name: Option<String>,
    pub cable_type: CableType,
    pub distance_km: f64,
}

#[derive(Debug, Clone)]
pub struct CableEndpoint {
    pub point: Point<f64>,
    pub cable_name: String,
    pub cable_type: CableType,
    pub is_landing_point: bool,
}

#[derive(Debug, Clone)]
pub struct Cable {
    pub name: String,
    pub path: Vec<Point<f64>>,
    pub cable_type: CableType,
    pub endpoints: Vec<CableEndpoint>,
}

pub async fn find_path(from: &Location, to: &Location, cache_dir: &PathBuf) -> Result<RoutingPath> {
    log::info!("Finding routing path from {:?} to {:?}", from, to);
    
    // Load cable infrastructure data
    let cables = load_all_cables(cache_dir).await?;
    
    // Calculate direct distance
    let from_point = Point::new(from.longitude, from.latitude);
    let to_point = Point::new(to.longitude, to.latitude);
    let direct_distance = from_point.haversine_distance(&to_point) / 1000.0; // Convert to km
    
    log::info!("Direct distance: {:.2} km", direct_distance);
    log::info!("Loaded {} cables total", cables.len());
    
    // Find optimal cable path
    let path = find_cable_path(from, to, &cables, direct_distance)?;
    
    Ok(path)
}

pub async fn load_all_cables(cache_dir: &PathBuf) -> Result<Vec<Cable>> {
    let mut cables = Vec::new();
    
    // Load submarine cables
    let submarine_cables = load_submarine_cables(cache_dir).await?;
    cables.extend(submarine_cables);
    
    // Load terrestrial cables
    let terrestrial_cables = load_terrestrial_cables(cache_dir).await?;
    cables.extend(terrestrial_cables);
    
    log::info!("Loaded {} total cables", cables.len());
    Ok(cables)
}

async fn load_submarine_cables(cache_dir: &PathBuf) -> Result<Vec<Cable>> {
    let cable_file = cache_dir.join("submarine_cables.kml");
    
    if !cable_file.exists() {
        log::warn!("Submarine cables file not found: {:?}", cable_file);
        return Ok(vec![]);
    }
    
    let content = fs::read_to_string(&cable_file)
        .context("Failed to read submarine cables file")?;
    
    // Parse KML content
    match content.parse::<Kml>() {
        Ok(kml) => {
            let cables = parse_kml_cables(kml, CableType::Submarine)?;
            log::info!("Loaded {} submarine cables", cables.len());
            Ok(cables)
        },
        Err(e) => {
            log::warn!("Failed to parse KML file: {}", e);
            Ok(vec![])
        }
    }
}

async fn load_terrestrial_cables(cache_dir: &PathBuf) -> Result<Vec<Cable>> {
    let cable_file = cache_dir.join("terrestrial_cables.geojson");
    
    if !cable_file.exists() {
        log::warn!("Terrestrial cables file not found: {:?}", cable_file);
        return Ok(vec![]);
    }
    
    let content = fs::read_to_string(&cable_file)?;
    
    match content.parse::<GeoJson>() {
        Ok(geojson) => {
            let cables = parse_geojson_cables(geojson, CableType::Terrestrial)?;
            log::info!("Loaded {} terrestrial cables", cables.len());
            Ok(cables)
        },
        Err(e) => {
            log::warn!("Failed to parse GeoJSON file: {}", e);
            Ok(vec![])
        }
    }
}

fn parse_kml_cables(_kml: Kml, cable_type: CableType) -> Result<Vec<Cable>> {
    let mut cables = Vec::new();
    
    // For now, create synthetic submarine cables representing major routes
    match cable_type {
        CableType::Submarine => {
            cables.push(create_trans_atlantic_cable());
            cables.push(create_trans_pacific_cable());
            cables.push(create_dateline_test_cable());
        },
        _ => {}
    }
    
    log::info!("Created {} synthetic cables", cables.len());
    Ok(cables)
}


fn create_trans_atlantic_cable() -> Cable {
    let path = vec![
        Point::new(-74.0, 40.7),   // New York
        Point::new(-50.0, 45.0),  // Mid-Atlantic waypoint
        Point::new(-30.0, 50.0),  // Mid-Atlantic waypoint 2
        Point::new(-8.0, 51.5),   // Ireland
        Point::new(0.1, 51.5),    // London
    ];
    
    let endpoints = vec![
        CableEndpoint {
            point: Point::new(-74.0, 40.7),
            cable_name: "TAT-14".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
        CableEndpoint {
            point: Point::new(0.1, 51.5),
            cable_name: "TAT-14".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
    ];
    
    Cable {
        name: "TAT-14 (Trans-Atlantic)".to_string(),
        path,
        cable_type: CableType::Submarine,
        endpoints,
    }
}

fn create_trans_pacific_cable() -> Cable {
    let path = vec![
        Point::new(-77.5, 39.03),   // Ashburn, Virginia
        Point::new(-122.4, 37.8),   // San Francisco
        Point::new(-157.8, 21.3),   // Hawaii
        Point::new(175.0, 20.0),    // Midway point - east of dateline
        Point::new(-175.0, -15.0),  // Fiji area - west of dateline (crosses dateline!)
        Point::new(153.0, -27.5),   // Brisbane, Australia
    ];
    
    let endpoints = vec![
        CableEndpoint {
            point: Point::new(-77.5, 39.03),
            cable_name: "TPC-5".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
        CableEndpoint {
            point: Point::new(153.0, -27.5),
            cable_name: "TPC-5".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
    ];
    
    Cable {
        name: "TPC-5 (Trans-Pacific)".to_string(),
        path,
        cable_type: CableType::Submarine,
        endpoints,
    }
}

fn create_dateline_test_cable() -> Cable {
    // Create a cable that explicitly crosses the dateline for testing
    let path = vec![
        Point::new(170.0, 0.0),     // East of dateline
        Point::new(-170.0, 0.0),   // West of dateline - should cross!
    ];
    
    let endpoints = vec![
        CableEndpoint {
            point: Point::new(170.0, 0.0),
            cable_name: "Dateline-Test".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
        CableEndpoint {
            point: Point::new(-170.0, 0.0),
            cable_name: "Dateline-Test".to_string(),
            cable_type: CableType::Submarine,
            is_landing_point: true,
        },
    ];
    
    Cable {
        name: "Dateline Test Cable".to_string(),
        path,
        cable_type: CableType::Submarine,
        endpoints,
    }
}

fn parse_geojson_cables(geojson: GeoJson, cable_type: CableType) -> Result<Vec<Cable>> {
    let mut cables = Vec::new();
    
    match geojson {
        GeoJson::FeatureCollection(fc) => {
            for feature in fc.features {
                if let Some(cable) = parse_geojson_feature(&feature, &cable_type)? {
                    cables.push(cable);
                }
            }
        },
        GeoJson::Feature(feature) => {
            if let Some(cable) = parse_geojson_feature(&feature, &cable_type)? {
                cables.push(cable);
            }
        },
        _ => {}
    }
    
    Ok(cables)
}

fn parse_geojson_feature(feature: &geojson::Feature, cable_type: &CableType) -> Result<Option<Cable>> {
    if let Some(ref geometry) = feature.geometry {
        let name = feature.properties
            .as_ref()
            .and_then(|props| props.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Cable")
            .to_string();
        
        let path = extract_coordinates_from_geometry(geometry);
        
        if path.len() >= 2 {
            let endpoints = vec![
                CableEndpoint {
                    point: path[0],
                    cable_name: name.clone(),
                    cable_type: cable_type.clone(),
                    is_landing_point: true,
                },
                CableEndpoint {
                    point: path[path.len() - 1],
                    cable_name: name.clone(),
                    cable_type: cable_type.clone(),
                    is_landing_point: true,
                },
            ];
            
            return Ok(Some(Cable {
                name,
                path,
                cable_type: cable_type.clone(),
                endpoints,
            }));
        }
    }
    
    Ok(None)
}

fn extract_coordinates_from_geometry(geometry: &geojson::Geometry) -> Vec<Point<f64>> {
    match &geometry.value {
        geojson::Value::LineString(coords) => {
            coords.iter()
                .map(|coord| Point::new(coord[0], coord[1]))
                .collect()
        },
        geojson::Value::MultiLineString(lines) => {
            lines.iter()
                .flat_map(|line| {
                    line.iter().map(|coord| Point::new(coord[0], coord[1]))
                })
                .collect()
        },
        geojson::Value::Point(coord) => {
            vec![Point::new(coord[0], coord[1])]
        },
        _ => vec![],
    }
}

fn find_cable_path(
    from: &Location,
    to: &Location,
    cables: &[Cable],
    direct_distance: f64,
) -> Result<RoutingPath> {
    let from_point = Point::new(from.longitude, from.latitude);
    let to_point = Point::new(to.longitude, to.latitude);
    
    let mut waypoints = vec![];
    let mut segments = vec![];
    
    // Add source location as first waypoint
    waypoints.push(Waypoint {
        latitude: from.latitude,
        longitude: from.longitude,
        name: from.city.clone().or_else(|| Some(format!("{}", from.ip))),
        cable_type: CableType::Unknown,
    });
    
    // Decide routing strategy based on distance
    if direct_distance > 3000.0 {
        // Long distance - try to use cable infrastructure
        if let Some(cable_route) = find_cable_route(&from_point, &to_point, cables) {
            log::info!("Using cable route with {} waypoints", cable_route.len());
            for point in cable_route {
                waypoints.push(Waypoint {
                    latitude: point.y(),
                    longitude: point.x(),
                    name: Some("Cable Waypoint".to_string()),
                    cable_type: CableType::Submarine,
                });
            }
        } else {
            log::info!("No cable route found, using direct path");
        }
    }
    
    // Add destination as final waypoint
    waypoints.push(Waypoint {
        latitude: to.latitude,
        longitude: to.longitude,
        name: to.city.clone().or_else(|| Some(format!("{}", to.ip))),
        cable_type: CableType::Unknown,
    });
    
    // Create segments between waypoints
    for i in 0..waypoints.len().saturating_sub(1) {
        let from_wp = &waypoints[i];
        let to_wp = &waypoints[i + 1];
        
        let from_point = Point::new(from_wp.longitude, from_wp.latitude);
        let to_point = Point::new(to_wp.longitude, to_wp.latitude);
        let distance = from_point.haversine_distance(&to_point) / 1000.0;
        
        segments.push(PathSegment {
            from: from_point,
            to: to_point,
            cable_name: to_wp.name.clone(),
            cable_type: to_wp.cable_type.clone(),
            distance_km: distance,
        });
    }
    
    let total_distance: f64 = segments.iter().map(|s| s.distance_km).sum();
    
    Ok(RoutingPath {
        waypoints,
        total_distance_km: total_distance,
        path_segments: segments,
    })
}

fn find_cable_route(
    from: &Point<f64>,
    to: &Point<f64>,
    cables: &[Cable],
) -> Option<Vec<Point<f64>>> {
    // Find the cable that can best connect these two points
    let mut best_cable: Option<&Cable> = None;
    let mut best_score = f64::INFINITY;
    
    for cable in cables {
        if cable.path.len() < 2 {
            continue;
        }
        
        // Calculate score based on how well this cable connects the points
        let start_dist = cable.path[0].haversine_distance(from) / 1000.0;
        let end_dist = cable.path[cable.path.len() - 1].haversine_distance(to) / 1000.0;
        let reverse_start_dist = cable.path[cable.path.len() - 1].haversine_distance(from) / 1000.0;
        let reverse_end_dist = cable.path[0].haversine_distance(to) / 1000.0;
        
        let forward_score = start_dist + end_dist;
        let reverse_score = reverse_start_dist + reverse_end_dist;
        let score = forward_score.min(reverse_score);
        
        if score < best_score && score < 2000.0 { // Only consider if endpoints are within 2000km
            best_score = score;
            best_cable = Some(cable);
        }
    }
    
    if let Some(cable) = best_cable {
        log::info!("Found cable route: {} with score {:.2} km", cable.name, best_score);
        
        // Find nearest endpoints and connect
        let mut route = vec![];
        
        // Find which direction to traverse the cable
        let start_dist = cable.path[0].haversine_distance(from) / 1000.0;
        let reverse_start_dist = cable.path[cable.path.len() - 1].haversine_distance(from) / 1000.0;
        
        if start_dist < reverse_start_dist {
            // Use cable path as-is
            let nearest_start = find_nearest_cable_point(from, &cable.path)?;
            let nearest_end = find_nearest_cable_point(to, &cable.path)?;
            
            route.push(nearest_start);
            // Add cable waypoints between start and end
            let cable_section = extract_cable_section(&cable.path, &nearest_start, &nearest_end);
            route.extend(cable_section);
            route.push(nearest_end);
        } else {
            // Use cable path in reverse
            let mut reversed_path = cable.path.clone();
            reversed_path.reverse();
            
            let nearest_start = find_nearest_cable_point(from, &reversed_path)?;
            let nearest_end = find_nearest_cable_point(to, &reversed_path)?;
            
            route.push(nearest_start);
            let cable_section = extract_cable_section(&reversed_path, &nearest_start, &nearest_end);
            route.extend(cable_section);
            route.push(nearest_end);
        }
        
        return Some(route);
    }
    
    None
}

fn find_nearest_cable_point(target: &Point<f64>, cable_path: &[Point<f64>]) -> Option<Point<f64>> {
    cable_path.iter()
        .min_by_key(|point| (point.haversine_distance(target) * 1000.0) as u64)
        .cloned()
}

fn extract_cable_section(
    cable_path: &[Point<f64>], 
    start: &Point<f64>, 
    end: &Point<f64>
) -> Vec<Point<f64>> {
    // Find indices of start and end points
    let start_idx = cable_path.iter().position(|p| p == start).unwrap_or(0);
    let end_idx = cable_path.iter().position(|p| p == end).unwrap_or(cable_path.len() - 1);
    
    if start_idx <= end_idx {
        cable_path[start_idx..=end_idx].to_vec()
    } else {
        cable_path[end_idx..=start_idx].iter().rev().cloned().collect()
    }
}