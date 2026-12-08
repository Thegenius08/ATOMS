use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Place {
    pub name: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub admin1: Option<String>,
    #[serde(default)]
    pub admin2: Option<String>,
    #[serde(default)]
    pub country_code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeocodeResponse {
    #[serde(default)]
    results: Option<Vec<Place>>,
}

async fn search_raw(query: &str, count: u8) -> Result<Vec<Place>> {
    let client = reqwest::Client::new();
    let resp = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[
            ("name", query.to_string()),
            ("count", count.to_string()),
            ("language", "it".to_string()),
            ("format", "json".to_string()),
        ])
        .send()
        .await
        .context("richiesta di geocoding fallita")?
        .error_for_status()
        .context("geocoding: risposta non riuscita")?;
    let body: GeocodeResponse = resp.json().await.context("geocoding: JSON non valido")?;
    Ok(body.results.unwrap_or_default())
}

/// Risolve un nome di città con Open-Meteo Geocoding API (nessuna chiave).
/// Restituisce il primo risultato.
pub async fn geocode(city: &str) -> Result<Place> {
    let mut results = search_raw(city, 1).await?;
    results
        .pop()
        .with_context(|| format!("nessun luogo trovato per '{city}'"))
}

/// Ricerca con suggerimenti (fino a `count` risultati).
pub async fn search_places(query: &str, count: u8) -> Result<Vec<Place>> {
    search_raw(query, count).await
}
