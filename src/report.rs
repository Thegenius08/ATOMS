use crate::consensus::consensus_for;
use crate::output::{DayConsensus, HourConsensus, Report};
use anyhow::{Context, Result};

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
                })
                .collect(),
        )
    } else {
        None
    };

    Ok(Report {
        location,
        latitude: forecast.latitude,
        longitude: forecast.longitude,
        timezone: forecast.timezone,
        models: models.to_vec(),
        days: days_out,
        hourly: hourly_out,
    })
}
