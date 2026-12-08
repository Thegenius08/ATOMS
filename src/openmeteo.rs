use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeMap;

/// Previsione grezza da Open-Meteo, con le serie tenute in mappe
/// `chiave -> valori` perché con 2+ modelli ogni chiave è suffissata
/// col nome del modello (es. `temperature_2m_max_ecmwf_ifs025`),
/// mentre con un solo modello non c'è suffisso.
#[derive(Debug, Clone, Default)]
pub struct Forecast {
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: String,
    pub daily_time: Vec<String>,
    pub daily: BTreeMap<String, Vec<Option<f64>>>,
    pub hourly_time: Vec<String>,
    pub hourly: BTreeMap<String, Vec<Option<f64>>>,
}

fn parse_series_map(obj: &Value) -> (Vec<String>, BTreeMap<String, Vec<Option<f64>>>) {
    let mut times: Vec<String> = Vec::new();
    let mut map: BTreeMap<String, Vec<Option<f64>>> = BTreeMap::new();
    let Some(obj) = obj.as_object() else {
        return (times, map);
    };
    for (key, val) in obj {
        let Some(arr) = val.as_array() else {
            continue;
        };
        if key == "time" {
            times = arr
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect();
        } else {
            let series: Vec<Option<f64>> = arr.iter().map(|v| v.as_f64()).collect();
            map.insert(key.clone(), series);
        }
    }
    (times, map)
}

/// Converte un payload JSON Open-Meteo (già decodificato) in `Forecast`.
pub fn parse_forecast(value: &Value) -> Result<Forecast> {
    let mut f = Forecast::default();
    f.latitude = value.get("latitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
    f.longitude = value
        .get("longitude")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    f.timezone = value
        .get("timezone")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    if let Some(daily) = value.get("daily") {
        let (t, m) = parse_series_map(daily);
        f.daily_time = t;
        f.daily = m;
    }
    if let Some(hourly) = value.get("hourly") {
        let (t, m) = parse_series_map(hourly);
        f.hourly_time = t;
        f.hourly = m;
    }
    Ok(f)
}

/// Scarica la previsione da Open-Meteo Forecast API (nessuna chiave).
pub async fn fetch_forecast(lat: f64, lon: f64, days: u8, models: &[String]) -> Result<Forecast> {
    let client = reqwest::Client::new();
    let resp = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            (
                "hourly",
                "temperature_2m,precipitation_probability,wind_speed_10m".to_string(),
            ),
            (
                "daily",
                "temperature_2m_max,temperature_2m_min,precipitation_sum,precipitation_probability_max,wind_speed_10m_max"
                    .to_string(),
            ),
            ("timezone", "auto".to_string()),
            ("forecast_days", days.to_string()),
            ("models", models.join(",")),
        ])
        .send()
        .await
        .context("richiesta a Open-Meteo fallita")?
        .error_for_status()
        .context("Open-Meteo: risposta non riuscita")?;
    let value: Value = resp.json().await.context("Open-Meteo: JSON non valido")?;
    if let Some(err) = value.get("error").and_then(|v| v.as_bool()) {
        if err {
            let reason = value
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("errore sconosciuto");
            anyhow::bail!("Open-Meteo: {reason}");
        }
    }
    parse_forecast(&value)
}
