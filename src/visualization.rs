use anyhow::Result;
use plotters::prelude::*;
use std::path::PathBuf;

use crate::geolocation::Location;
use crate::routing::{RoutingPath, CableType};

const EARTH_RADIUS_KM: f64 = 6371.0;

pub async fn create_map(
    from: &Location,
    to: &Location,
    path: &RoutingPath,
    output_path: &PathBuf,
    width: u32,
    height: u32,
) -> Result<()> {
    log::info!("Creating map visualization: {}x{}", width, height);
    
    // Calculate map bounds
    let bounds = calculate_bounds(from, to, path);
    
    // Create the drawing backend
    let root = BitMapBackend::new(output_path, (width, height))
        .into_drawing_area();
    
    root.fill(&WHITE)?;
    
    let mut chart = ChartBuilder::on(&root)
        .caption(&format!("IP Route Map: {} → {}", from.ip, to.ip), ("sans-serif", 30).into_font())
        .margin(20)
        .x_label_area_size(50)
        .y_label_area_size(70)
        .build_cartesian_2d(
            bounds.min_lon..bounds.max_lon,
            bounds.min_lat..bounds.max_lat,
        )?;
    
    chart
        .configure_mesh()
        .y_desc("Latitude")
        .x_desc("Longitude")
        .axis_desc_style(("sans-serif", 15))
        .draw()?;
    
    // Draw world coastlines if available
    draw_world_borders(&mut chart).await.unwrap_or_else(|e| {
        log::warn!("Could not draw world borders: {}", e);
    });
    
    // Draw the routing path
    draw_routing_path(&mut chart, path)?;
    
    // Draw source and destination points
    draw_location_point(&mut chart, from, &RED, "Source")?;
    draw_location_point(&mut chart, to, &BLUE, "Destination")?;
    
    // Draw waypoints
    for (i, waypoint) in path.waypoints.iter().enumerate() {
        if i > 0 && i < path.waypoints.len() - 1 {
            let color = match waypoint.cable_type {
                CableType::Submarine => &CYAN,
                CableType::Terrestrial => &GREEN,
                CableType::Unknown => &MAGENTA,
            };
            
            chart.draw_series(PointSeries::of_element(
                vec![(waypoint.longitude, waypoint.latitude)],
                5,
                color,
                &|c, s, st| {
                    return EmptyElement::at(c) + Circle::new((0, 0), s, st.filled());
                },
            ))?
            .label(&format!("Waypoint {}: {}", 
                i, 
                waypoint.name.as_ref().unwrap_or(&"Unknown".to_string())
            ))
            .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 10, y)], color));
        }
    }
    
    // Add legend and statistics
    chart
        .configure_series_labels()
        .background_style(&WHITE.mix(0.8))
        .border_style(&BLACK)
        .draw()?;
    
    // Add statistics text
    let stats_text = format!(
        "Total Distance: {:.2} km\nSegments: {}\nWaypoints: {}",
        path.total_distance_km,
        path.path_segments.len(),
        path.waypoints.len()
    );
    
    root.draw_text(
        &stats_text,
        &TextStyle::from(("sans-serif", 16).into_font()).color(&BLACK),
        (20, height as i32 - 80),
    )?;
    
    root.present()?;
    
    log::info!("Map saved successfully to: {:?}", output_path);
    Ok(())
}

struct MapBounds {
    min_lat: f64,
    max_lat: f64,
    min_lon: f64,
    max_lon: f64,
}

fn calculate_bounds(from: &Location, to: &Location, path: &RoutingPath) -> MapBounds {
    let mut min_lat = from.latitude.min(to.latitude);
    let mut max_lat = from.latitude.max(to.latitude);
    let mut min_lon = from.longitude.min(to.longitude);
    let mut max_lon = from.longitude.max(to.longitude);
    
    // Expand bounds to include all waypoints
    for waypoint in &path.waypoints {
        min_lat = min_lat.min(waypoint.latitude);
        max_lat = max_lat.max(waypoint.latitude);
        min_lon = min_lon.min(waypoint.longitude);
        max_lon = max_lon.max(waypoint.longitude);
    }
    
    // Add padding (10% of the range)
    let lat_range = max_lat - min_lat;
    let lon_range = max_lon - min_lon;
    let lat_padding = lat_range * 0.1;
    let lon_padding = lon_range * 0.1;
    
    MapBounds {
        min_lat: (min_lat - lat_padding).max(-90.0),
        max_lat: (max_lat + lat_padding).min(90.0),
        min_lon: (min_lon - lon_padding).max(-180.0),
        max_lon: (max_lon + lon_padding).min(180.0),
    }
}

async fn draw_world_borders<DB: DrawingBackend>(
    chart: &mut ChartContext<'_, DB, Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>>,
) -> Result<()> where <DB as DrawingBackend>::ErrorType: 'static {
    // This is a simplified implementation
    // In a real application, you would load and render actual world border data
    
    // Draw basic grid lines as a placeholder
    chart.draw_series(LineSeries::new(
        (-180..=180).step_by(30).map(|x| (x as f64, -90.0)),
        &RGBColor(128, 128, 128).mix(0.3),
    ))?;
    
    chart.draw_series(LineSeries::new(
        (-90..=90).step_by(30).map(|y| (-180.0, y as f64)),
        &RGBColor(128, 128, 128).mix(0.3),
    ))?;
    
    Ok(())
}

fn draw_routing_path<DB: DrawingBackend>(
    chart: &mut ChartContext<'_, DB, Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>>,
    path: &RoutingPath,
) -> Result<()> where <DB as DrawingBackend>::ErrorType: 'static {
    // Draw path segments
    for segment in &path.path_segments {
        let color = match segment.cable_type {
            CableType::Submarine => &BLUE,
            CableType::Terrestrial => &GREEN,
            CableType::Unknown => &BLACK,
        };
        
        let points = vec![
            (segment.from.x(), segment.from.y()),
            (segment.to.x(), segment.to.y()),
        ];
        
        chart.draw_series(LineSeries::new(points, color.stroke_width(2)))?;
    }
    
    Ok(())
}

fn draw_location_point<'a, DB: DrawingBackend>(
    chart: &mut ChartContext<'a, DB, Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>>,
    location: &Location,
    color: &'a RGBColor,
    label: &str,
) -> Result<()> where <DB as DrawingBackend>::ErrorType: 'static {
    // Draw the point
    chart.draw_series(PointSeries::of_element(
        vec![(location.longitude, location.latitude)],
        8,
        color,
        &|c, s, st| {
            return EmptyElement::at(c) + Circle::new((0, 0), s, st.filled());
        },
    ))?
    .label(&format!("{}: {} ({})", 
        label, 
        location.city.as_ref().unwrap_or(&"Unknown".to_string()),
        location.ip
    ))
    .legend(move |(x, y)| PathElement::new(vec![(x, y), (x + 10, y)], color));
    
    Ok(())
}