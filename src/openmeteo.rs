use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Modelli usati di default (web e CLI): 8 modelli globali Open-Meteo.
/// Alcuni modelli hanno orizzonte più corto (ICON 7 giorni, Météo-France
/// 4 giorni) o non restituiscono qualche variabile (es. JMA non dà la
/// probabilità di precipitazione): i valori nulli vengono saltati dal
/// consenso, quindi il conteggio dei modelli varia per variabile/giorno.
pub const DEFAULT_MODELS_8: &str =
    "ecmwf_ifs025,gfs_seamless,icon_seamless,meteofrance_seamless,gem_seamless,ukmo_seamless,jma_seamless,metno_seamless";
/// Modelli originali (4), usati come ripiego se la chiamata a 8 fallisce.
pub const FALLBACK_MODELS_4: &str =
    "ecmwf_ifs025,gfs_seamless,icon_seamless,meteofrance_seamless";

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
    /// Serie giornaliere di stringhe (alba/tramonto): i valori numerici
    /// non esistono, quindi vivono in una mappa separata.
    pub daily_str: BTreeMap<String, Vec<Option<String>>>,
    pub hourly_time: Vec<String>,
    pub hourly: BTreeMap<String, Vec<Option<f64>>>,
    pub minutely_time: Vec<String>,
    pub minutely: BTreeMap<String, Vec<Option<f64>>>,
    pub current: Option<Current>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Current {
    pub time: String,
    pub temperature: Option<f64>,
    pub apparent_temperature: Option<f64>,
    pub relative_humidity: Option<f64>,
    pub weather_code: Option<i64>,
    pub surface_pressure: Option<f64>,
    pub wind_speed: Option<f64>,
    pub wind_direction: Option<f64>,
    pub wind_gusts: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AirQuality {
    pub european_aqi: Option<f64>,
    pub pm2_5: Option<f64>,
    pub pm10: Option<f64>,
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

fn parse_str_series_map(obj: &Value) -> BTreeMap<String, Vec<Option<String>>> {
    let mut map: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new();
    let Some(obj) = obj.as_object() else {
        return map;
    };
    for (key, val) in obj {
        if key == "time" {
            continue;
        }
        let Some(arr) = val.as_array() else {
            continue;
        };
        let series: Vec<Option<String>> = arr
            .iter()
            .map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
        // Tiene solo le serie che contengono almeno una stringa
        // (alba/tramonto); le numeriche restano nella mappa f64.
        if series.iter().any(|v| v.is_some()) {
            map.insert(key.clone(), series);
        }
    }
    map
}

fn parse_current(value: &Value) -> Option<Current> {
    let c = value.get("current")?;
    let mut cur = Current {
        time: c.get("time").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        ..Default::default()
    };
    cur.temperature = c.get("temperature_2m").and_then(|v| v.as_f64());
    cur.apparent_temperature = c.get("apparent_temperature").and_then(|v| v.as_f64());
    cur.relative_humidity = c.get("relative_humidity_2m").and_then(|v| v.as_f64());
    cur.weather_code = c.get("weather_code").and_then(|v| v.as_i64());
    cur.surface_pressure = c.get("surface_pressure").and_then(|v| v.as_f64());
    cur.wind_speed = c.get("wind_speed_10m").and_then(|v| v.as_f64());
    cur.wind_direction = c.get("wind_direction_10m").and_then(|v| v.as_f64());
    cur.wind_gusts = c.get("wind_gusts_10m").and_then(|v| v.as_f64());
    Some(cur)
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
        f.daily_str = parse_str_series_map(daily);
    }
    if let Some(hourly) = value.get("hourly") {
        let (t, m) = parse_series_map(hourly);
        f.hourly_time = t;
        f.hourly = m;
    }
    if let Some(min) = value.get("minutely_15") {
        let (t, m) = parse_series_map(min);
        f.minutely_time = t;
        f.minutely = m;
    }
    f.current = parse_current(value);
    Ok(f)
}

fn check_api_error(value: &Value) -> Result<()> {
    if let Some(true) = value.get("error").and_then(|v| v.as_bool()) {
        let reason = value
            .get("reason")
            .and_then(|v| v.as_str())
            .unwrap_or("errore sconosciuto");
        anyhow::bail!("Open-Meteo: {reason}");
    }
    Ok(())
}

const HOURLY_VARS: &str = "temperature_2m,apparent_temperature,precipitation,precipitation_probability,weather_code,relative_humidity_2m,dew_point_2m,surface_pressure,wind_speed_10m,wind_direction_10m,wind_gusts_10m,cloud_cover,visibility,uv_index";
const DAILY_VARS: &str = "temperature_2m_max,temperature_2m_min,apparent_temperature_max,apparent_temperature_min,precipitation_sum,precipitation_probability_max,wind_speed_10m_max,wind_gusts_10m_max,wind_direction_10m_dominant,uv_index_max,sunrise,sunset";
const CURRENT_VARS: &str = "temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,surface_pressure,wind_speed_10m,wind_direction_10m,wind_gusts_10m";

/// Scarica la previsione completa (corrente + oraria + giornaliera +
/// 15 minuti) per i modelli dati. Se la chiamata fallisce, l'errore
/// viene propagato e il chiamante può riprovare con meno modelli.
pub async fn fetch_full_forecast(
    lat: f64,
    lon: f64,
    days: u8,
    models: &[String],
) -> Result<Forecast> {
    let client = reqwest::Client::new();
    let resp = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            ("current", CURRENT_VARS.to_string()),
            ("hourly", HOURLY_VARS.to_string()),
            ("daily", DAILY_VARS.to_string()),
            ("minutely_15", "precipitation".to_string()),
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
    check_api_error(&value)?;
    parse_forecast(&value)
}

/// Previsione completa con ripiego: prima 8 modelli, se la chiamata
/// fallisce riprova con i 4 originali. Restituisce anche i modelli
/// effettivamente usati.
pub async fn fetch_full_with_fallback(
    lat: f64,
    lon: f64,
    days: u8,
    models: &[String],
) -> Result<(Forecast, Vec<String>)> {
    match fetch_full_forecast(lat, lon, days, models).await {
        Ok(f) => Ok((f, models.to_vec())),
        Err(e) => {
            let fallback: Vec<String> = FALLBACK_MODELS_4
                .split(',')
                .map(|s| s.to_string())
                .collect();
            if models == &fallback {
                return Err(e);
            }
            let f = fetch_full_forecast(lat, lon, days, &fallback).await?;
            Ok((f, fallback))
        }
    }
}

/// Qualità dell'aria (best-effort): `None` se l'API non risponde.
pub async fn fetch_air_quality(lat: f64, lon: f64) -> Option<AirQuality> {
    let client = reqwest::Client::new();
    let resp = client
        .get("https://air-quality-api.open-meteo.com/v1/air-quality")
        .query(&[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            ("current", "european_aqi,pm2_5,pm10".to_string()),
            ("timezone", "auto".to_string()),
        ])
        .send()
        .await
        .ok()?;
    let value: Value = resp.json().await.ok()?;
    let cur = value.get("current")?;
    Some(AirQuality {
        european_aqi: cur.get("european_aqi").and_then(|v| v.as_f64()),
        pm2_5: cur.get("pm2_5").and_then(|v| v.as_f64()),
        pm10: cur.get("pm10").and_then(|v| v.as_f64()),
    })
}

/// Scarica la previsione da Open-Meteo Forecast API (nessuna chiave).
/// Versione leggera usata dalla CLI (oraria/giornaliera essenziali).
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
    check_api_error(&value)?;
    parse_forecast(&value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_full_payload_with_current_and_minutely() {
        let v: Value = serde_json::json!({
            "latitude": 45.6, "longitude": 9.24, "timezone": "Europe/Rome",
            "current": {"time": "2026-12-08T11:00", "temperature_2m": 1.3,
                        "weather_code": 2, "wind_speed_10m": 4.3},
            "daily": {"time": ["2026-12-08"],
                      "temperature_2m_max_ecmwf_ifs025": [5.4],
                      "sunrise_ecmwf_ifs025": ["2026-12-08T07:49"]},
            "minutely_15": {"time": ["2026-12-08T11:30"],
                            "precipitation_ecmwf_ifs025": [0.0]}
        });
        let f = parse_forecast(&v).unwrap();
        assert_eq!(f.current.as_ref().unwrap().temperature, Some(1.3));
        assert_eq!(f.current.as_ref().unwrap().weather_code, Some(2));
        assert_eq!(f.minutely_time, vec!["2026-12-08T11:30".to_string()]);
        assert_eq!(
            f.daily_str
                .get("sunrise_ecmwf_ifs025")
                .unwrap()[0]
                .as_deref(),
            Some("2026-12-08T07:49")
        );
    }
}
