use crate::consensus::{consensus_for, Stats};
use crate::openmeteo::{AirQuality, Current};
use crate::output::{DayConsensus, HourConsensus, Report};
use crate::weather::{confidence_score, derive_alerts, Alert, Confidence};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;

/// Risolve una posizione a (latitudine, longitudine, etichetta).
///
/// Precedenza: città (via geocoding Open-Meteo) > coordinate lat/lon.
pub async fn resolve_location(
    city: Option<&str>,
    lat: Option<f64>,
    lon: Option<f64>,
) -> Result<(f64, f64, String)> {
    match (city, lat, lon) {
        (Some(city), _, _) => {
            let place = crate::geocode::geocode(city)
                .await
                .with_context(|| format!("geocoding di '{city}' fallito"))?;
            let label = match (&place.admin1, &place.country) {
                (Some(a), Some(c)) => format!("{}, {}, {}", place.name, a, c),
                (_, Some(c)) => format!("{}, {}", place.name, c),
                _ => place.name.clone(),
            };
            Ok((place.latitude, place.longitude, label))
        }
        (None, Some(lat), Some(lon)) => Ok((lat, lon, format!("{lat:.4}, {lon:.4}"))),
        _ => anyhow::bail!("serve una città oppure latitudine e longitudine"),
    }
}

/// Costruisce il report di consenso per una posizione, riutilizzato
/// sia dalla CLI sia dal server web.
pub async fn build_report(
    city: Option<&str>,
    lat: Option<f64>,
    lon: Option<f64>,
    days: u8,
    models: &[String],
    hourly: bool,
) -> Result<Report> {
    let (lat, lon, location) = resolve_location(city, lat, lon).await?;
    let forecast = crate::openmeteo::fetch_forecast(lat, lon, days, models).await?;

    // Scale di riferimento per l'accordo (vedi consensus.rs).
    let days_out: Vec<DayConsensus> = forecast
        .daily_time
        .iter()
        .enumerate()
        .map(|(i, date)| DayConsensus {
            date: date.clone(),
            temperature_max: consensus_for(&forecast.daily, "temperature_2m_max", models, i, 10.0),
            temperature_min: consensus_for(&forecast.daily, "temperature_2m_min", models, i, 10.0),
            precipitation_sum: consensus_for(&forecast.daily, "precipitation_sum", models, i, 10.0),
            precipitation_probability_max: consensus_for(
                &forecast.daily,
                "precipitation_probability_max",
                models,
                i,
                50.0,
            ),
            wind_speed_max: consensus_for(&forecast.daily, "wind_speed_10m_max", models, i, 20.0),
            ..Default::default()
        })
        .collect();

    let hourly_out = if hourly {
        Some(
            forecast
                .hourly_time
                .iter()
                .enumerate()
                .map(|(i, time)| HourConsensus {
                    time: time.clone(),
                    temperature: consensus_for(&forecast.hourly, "temperature_2m", models, i, 10.0),
                    precipitation_probability: consensus_for(
                        &forecast.hourly,
                        "precipitation_probability",
                        models,
                        i,
                        50.0,
                    ),
                    wind_speed: consensus_for(&forecast.hourly, "wind_speed_10m", models, i, 20.0),
                    ..Default::default()
                })
                .collect(),
        )
    } else {
        None
    };

    Ok(Report {
        location,
        // Coordinate RICHIESTE (geocoding), non quelle eco di
        // Open-Meteo: con più modelli la risposta riporta il punto
        // di griglia del modello (es. Lissone 45.61236 -> 45.5,
        // 9.23985 -> 9.25), che non è la località chiesta.
        latitude: lat,
        longitude: lon,
        timezone: forecast.timezone,
        models: models.to_vec(),
        days: days_out,
        hourly: hourly_out,
    })
}

// ---------------------------------------------------------------------------
// Report completo (web): corrente, oraria estesa, 15 minuti, AQI,
// allerte e confidenza. Riutilizza Report/DayConsensus/HourConsensus
// con i campi aggiuntivi, così /api/consensus resta compatibile.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct MinutelyPoint {
    pub time: String,
    /// Mediana delle precipitazioni (mm) tra i modelli.
    pub precipitation: Option<Stats>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FullReport {
    pub location: String,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: String,
    pub models: Vec<String>,
    /// Modelli che hanno restituito almeno un valore (fonti attive).
    #[serde(default)]
    pub models_active: Vec<String>,
    /// ISO 8601 con offset, ora di generazione in Europe/Rome
    /// (non UTC: l'ora mostrata in pagina deve coincidere con l'ora locale).
    pub generated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Current>,
    pub days: Vec<DayConsensus>,
    pub hourly: Vec<HourConsensus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub minutely: Vec<MinutelyPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air_quality: Option<AirQuality>,
    #[serde(default)]
    pub alerts: Vec<Alert>,
    pub confidence: Confidence,
}

/// Moda (valore più frequente) di una lista di codici interi.
fn mode_code(values: &[f64]) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    for v in values {
        *counts.entry(*v as i64).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)))
        .map(|(code, _)| code)
}

/// Prima stringa non vuota per una variabile giornaliera (alba/tramonto),
/// presa dal primo modello che la fornisce.
fn first_str(
    series: &BTreeMap<String, Vec<Option<String>>>,
    base: &str,
    models: &[String],
    idx: usize,
) -> Option<String> {
    for model in models {
        let key = format!("{base}_{model}");
        if let Some(values) = series.get(&key) {
            if let Some(Some(v)) = values.get(idx) {
                // "2026-12-08T07:49" -> "07:49"
                return Some(v.split('T').nth(1).unwrap_or(v).to_string());
            }
        }
    }
    // Ripiego sulla chiave base senza suffisso.
    if let Some(values) = series.get(base) {
        if let Some(Some(v)) = values.get(idx) {
            return Some(v.split('T').nth(1).unwrap_or(v).to_string());
        }
    }
    None
}

/// Costruisce il report completo per il web (giorni 1-10, oraria sempre).
pub async fn build_full_report(
    city: Option<&str>,
    lat: Option<f64>,
    lon: Option<f64>,
    days: u8,
    models: &[String],
) -> Result<FullReport> {
    let (lat, lon, location) = resolve_location(city, lat, lon).await?;
    let (forecast, used_models) =
        crate::openmeteo::fetch_full_with_fallback(lat, lon, days, models).await?;
    let models = &used_models;
    let air_quality = crate::openmeteo::fetch_air_quality(lat, lon).await;

    let days_out: Vec<DayConsensus> = forecast
        .daily_time
        .iter()
        .enumerate()
        .map(|(i, date)| DayConsensus {
            date: date.clone(),
            temperature_max: consensus_for(&forecast.daily, "temperature_2m_max", models, i, 10.0),
            temperature_min: consensus_for(&forecast.daily, "temperature_2m_min", models, i, 10.0),
            apparent_temperature_max: consensus_for(
                &forecast.daily,
                "apparent_temperature_max",
                models,
                i,
                10.0,
            ),
            apparent_temperature_min: consensus_for(
                &forecast.daily,
                "apparent_temperature_min",
                models,
                i,
                10.0,
            ),
            precipitation_sum: consensus_for(&forecast.daily, "precipitation_sum", models, i, 10.0),
            precipitation_probability_max: consensus_for(
                &forecast.daily,
                "precipitation_probability_max",
                models,
                i,
                50.0,
            ),
            wind_speed_max: consensus_for(&forecast.daily, "wind_speed_10m_max", models, i, 20.0),
            wind_gusts_max: consensus_for(&forecast.daily, "wind_gusts_10m_max", models, i, 20.0),
            wind_direction: consensus_for(
                &forecast.daily,
                "wind_direction_10m_dominant",
                models,
                i,
                180.0,
            ),
            uv_index_max: consensus_for(&forecast.daily, "uv_index_max", models, i, 5.0),
            sunrise: first_str(&forecast.daily_str, "sunrise", models, i),
            sunset: first_str(&forecast.daily_str, "sunset", models, i),
        })
        .collect();

    let hourly_out: Vec<HourConsensus> = forecast
        .hourly_time
        .iter()
        .enumerate()
        .map(|(i, time)| {
            let code_values = crate::consensus::extract_model_values(
                &forecast.hourly,
                "weather_code",
                models,
                i,
            );
            HourConsensus {
                time: time.clone(),
                temperature: consensus_for(&forecast.hourly, "temperature_2m", models, i, 10.0),
                apparent_temperature: consensus_for(
                    &forecast.hourly,
                    "apparent_temperature",
                    models,
                    i,
                    10.0,
                ),
                precipitation: consensus_for(&forecast.hourly, "precipitation", models, i, 5.0),
                precipitation_probability: consensus_for(
                    &forecast.hourly,
                    "precipitation_probability",
                    models,
                    i,
                    50.0,
                ),
                weather_code: mode_code(&code_values),
                relative_humidity: consensus_for(
                    &forecast.hourly,
                    "relative_humidity_2m",
                    models,
                    i,
                    50.0,
                ),
                dew_point: consensus_for(&forecast.hourly, "dew_point_2m", models, i, 10.0),
                surface_pressure: consensus_for(
                    &forecast.hourly,
                    "surface_pressure",
                    models,
                    i,
                    30.0,
                ),
                wind_speed: consensus_for(&forecast.hourly, "wind_speed_10m", models, i, 20.0),
                wind_direction: consensus_for(
                    &forecast.hourly,
                    "wind_direction_10m",
                    models,
                    i,
                    180.0,
                ),
                wind_gusts: consensus_for(&forecast.hourly, "wind_gusts_10m", models, i, 20.0),
                cloud_cover: consensus_for(&forecast.hourly, "cloud_cover", models, i, 50.0),
                visibility: consensus_for(&forecast.hourly, "visibility", models, i, 10000.0),
                uv_index: consensus_for(&forecast.hourly, "uv_index", models, i, 5.0),
            }
        })
        .collect();

    let minutely: Vec<MinutelyPoint> = forecast
        .minutely_time
        .iter()
        .enumerate()
        .map(|(i, time)| MinutelyPoint {
            time: time.clone(),
            precipitation: consensus_for(&forecast.minutely, "precipitation", models, i, 5.0),
        })
        .collect();

    // Confidenza: accordo medio di max/min su tutti i giorni.
    let mut agreements: Vec<f64> = Vec::new();
    let mut spreads: Vec<f64> = Vec::new();
    for d in &days_out {
        for s in [d.temperature_max, d.temperature_min] {
            if let Some(s) = s {
                agreements.push(s.agreement);
                spreads.push(s.spread);
            }
        }
    }
    let mut confidence = confidence_score(&agreements);
    confidence.dispersion = if spreads.is_empty() {
        0.0
    } else {
        spreads.iter().sum::<f64>() / spreads.len() as f64
    };

    // Allerte derivate dai dati.
    let min_visibility = hourly_out
        .iter()
        .filter_map(|h| h.visibility.map(|s| s.median))
        .fold(f64::INFINITY, f64::min);
    let min_visibility = if min_visibility.is_finite() {
        Some(min_visibility)
    } else {
        None
    };
    let max_humidity = hourly_out
        .iter()
        .filter_map(|h| h.relative_humidity.map(|s| s.median))
        .fold(f64::NEG_INFINITY, f64::max);
    let max_humidity = if max_humidity.is_finite() {
        Some(max_humidity)
    } else {
        None
    };
    let alerts = derive_alerts(
        &days_out
            .iter()
            .map(|d| d.temperature_min)
            .collect::<Vec<_>>(),
        &days_out.iter().map(|d| d.date.clone()).collect::<Vec<_>>(),
        &days_out
            .iter()
            .map(|d| d.precipitation_probability_max)
            .collect::<Vec<_>>(),
        &days_out
            .iter()
            .map(|d| d.wind_gusts_max)
            .collect::<Vec<_>>(),
        min_visibility,
        max_humidity,
    );

    let models_active = crate::openmeteo::active_models(&forecast, models);
    Ok(FullReport {
        location,
        // Vedi sopra: coordinate richieste, non punto di griglia.
        latitude: lat,
        longitude: lon,
        timezone: forecast.timezone,
        models: models.to_vec(),
        models_active,
        generated_at: chrono::Utc::now()
            .with_timezone(&chrono_tz::Europe::Rome)
            .to_rfc3339(),
        current: forecast.current.clone(),
        days: days_out,
        hourly: hourly_out,
        minutely,
        air_quality,
        alerts,
        confidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_code_picks_most_frequent() {
        assert_eq!(mode_code(&[2.0, 2.0, 0.0, 3.0]), Some(2));
        assert_eq!(mode_code(&[]), None);
    }

    #[test]
    fn first_str_extracts_time() {
        let mut map: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new();
        map.insert(
            "sunrise_ecmwf_ifs025".into(),
            vec![Some("2026-12-08T07:49".into())],
        );
        assert_eq!(
            first_str(&map, "sunrise", &["ecmwf_ifs025".to_string()], 0).as_deref(),
            Some("07:49")
        );
        assert_eq!(first_str(&map, "sunset", &["ecmwf_ifs025".to_string()], 0), None);
    }
}
