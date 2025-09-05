use anyhow::{Result, Context};
use maxminddb::{geoip2, Reader};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    pub ip: IpAddr,
    pub latitude: f64,
    pub longitude: f64,
    pub city: Option<String>,
    pub country: Option<String>,
    pub country_code: Option<String>,
}

pub async fn lookup_ip(ip: IpAddr, cache_dir: &PathBuf) -> Result<Location> {
    let geolite_path = cache_dir.join("GeoLite2-City.mmdb");
    
    if !geolite_path.exists() {
        log::warn!("GeoLite2 database not found, using fallback location lookup");
        return fallback_lookup(ip).await;
    }
    
    let reader = Reader::open_readfile(&geolite_path)
        .context("Failed to open GeoLite2 database")?;
    
    let city: geoip2::City = reader.lookup(ip)
        .context("Failed to lookup IP in GeoLite2 database")?;
    
    let location = Location {
        ip,
        latitude: city.location
            .as_ref()
            .and_then(|loc| loc.latitude)
            .unwrap_or(0.0),
        longitude: city.location
            .as_ref()
            .and_then(|loc| loc.longitude)
            .unwrap_or(0.0),
        city: city.city
            .as_ref()
            .and_then(|c| c.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|s| s.to_string()),
        country: city.country
            .as_ref()
            .and_then(|c| c.names.as_ref())
            .and_then(|names| names.get("en"))
            .map(|s| s.to_string()),
        country_code: city.country
            .as_ref()
            .and_then(|c| c.iso_code)
            .map(|s| s.to_string()),
    };
    
    Ok(location)
}

async fn fallback_lookup(ip: IpAddr) -> Result<Location> {
    log::info!("Using fallback geolocation lookup for {}", ip);
    
    // Try ip-api.com as a fallback (free tier)
    let url = format!("http://ip-api.com/json/{}", ip);
    
    #[derive(Deserialize)]
    struct IpApiResponse {
        lat: Option<f64>,
        lon: Option<f64>,
        city: Option<String>,
        country: Option<String>,
        #[serde(rename = "countryCode")]
        country_code: Option<String>,
        status: String,
    }
    
    match reqwest::get(&url).await {
        Ok(response) => {
            if let Ok(data) = response.json::<IpApiResponse>().await {
                if data.status == "success" {
                    return Ok(Location {
                        ip,
                        latitude: data.lat.unwrap_or(0.0),
                        longitude: data.lon.unwrap_or(0.0),
                        city: data.city,
                        country: data.country,
                        country_code: data.country_code,
                    });
                }
            }
        },
        Err(e) => {
            log::warn!("Fallback lookup failed: {}", e);
        }
    }
    
    // Final fallback - return a location with coordinates (0,0)
    log::warn!("All geolocation lookups failed for {}, using default location", ip);
    Ok(Location {
        ip,
        latitude: 0.0,
        longitude: 0.0,
        city: Some("Unknown".to_string()),
        country: Some("Unknown".to_string()),
        country_code: Some("XX".to_string()),
    })
}