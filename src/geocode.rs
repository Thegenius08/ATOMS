use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Place {
    pub name: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    #[serde(default)]
    pub admin1: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GeocodeResponse {
    #[serde(default)]
    results: Option<Vec<Place>>,
}

/// Risolve un nome di città con Open-Meteo Geocoding API (nessuna chiave).
/// Restituisce il primo risultato.
pub async fn geocode(city: &str) -> Result<Place> {
    let client = reqwest::Client::new();
    let resp = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[
            ("name", city),
            ("count", "1"),
            ("language", "it"),
            ("format", "json"),
        ])
        .send()
        .await
        .context("richiesta di geocoding fallita")?
        .error_for_status()
        .context("geocoding: risposta non riuscita")?;
    let body: GeocodeResponse = resp.json().await.context("geocoding: JSON non valido")?;
    body.results
        .and_then(|mut r| r.pop())
        .with_context(|| format!("nessun luogo trovato per '{city}'"))
}
