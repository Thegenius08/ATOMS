use anyhow::{Context, Result};
use atoms::cli::Args;
use atoms::consensus::consensus_for;
use atoms::output::{DayConsensus, HourConsensus, Report};
use clap::Parser;

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();
    args.validate()?;

    let (lat, lon, location) = match (&args.city, args.lat, args.lon) {
        (Some(city), _, _) => {
            let place = atoms::geocode::geocode(city)
                .await
                .with_context(|| format!("geocoding di '{city}' fallito"))?;
            let label = match (&place.admin1, &place.country) {
                (Some(a), Some(c)) => format!("{}, {}, {}", place.name, a, c),
                (_, Some(c)) => format!("{}, {}", place.name, c),
                _ => place.name.clone(),
            };
            (place.latitude, place.longitude, label)
        }
        (None, Some(lat), Some(lon)) => (lat, lon, format!("{lat:.4}, {lon:.4}")),
        _ => unreachable!("validazione CLI"),
    };

    let models = args.model_list();
    let forecast = atoms::openmeteo::fetch_forecast(lat, lon, args.days, &models).await?;

    // Scale di riferimento per l'accordo (vedi consensus.rs).
    let days: Vec<DayConsensus> = forecast
        .daily_time
        .iter()
        .enumerate()
        .map(|(i, date)| DayConsensus {
            date: date.clone(),
            temperature_max: consensus_for(&forecast.daily, "temperature_2m_max", &models, i, 10.0),
            temperature_min: consensus_for(&forecast.daily, "temperature_2m_min", &models, i, 10.0),
            precipitation_sum: consensus_for(&forecast.daily, "precipitation_sum", &models, i, 10.0),
            precipitation_probability_max: consensus_for(
                &forecast.daily,
                "precipitation_probability_max",
                &models,
                i,
                50.0,
            ),
            wind_speed_max: consensus_for(&forecast.daily, "wind_speed_10m_max", &models, i, 20.0),
        })
        .collect();

    let hourly = if args.hourly {
        Some(
            forecast
                .hourly_time
                .iter()
                .enumerate()
                .map(|(i, time)| HourConsensus {
                    time: time.clone(),
                    temperature: consensus_for(&forecast.hourly, "temperature_2m", &models, i, 10.0),
                    precipitation_probability: consensus_for(
                        &forecast.hourly,
                        "precipitation_probability",
                        &models,
                        i,
                        50.0,
                    ),
                    wind_speed: consensus_for(&forecast.hourly, "wind_speed_10m", &models, i, 20.0),
                })
                .collect(),
        )
    } else {
        None
    };

    let report = Report {
        location,
        latitude: forecast.latitude,
        longitude: forecast.longitude,
        timezone: forecast.timezone,
        models,
        days,
        hourly,
    };

    if args.json {
        atoms::output::print_json(&report)?;
    } else {
        atoms::output::print_human(&report);
    }
    Ok(())
}
