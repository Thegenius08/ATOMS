use crate::consensus::Stats;
use chrono::NaiveDate;
use serde::Serialize;

/// "2026-12-08" -> "08/12/2026" (restituisce l'input se non è una data).
fn format_date(date: &str) -> String {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|_| date.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct DayConsensus {
    pub date: String,
    pub temperature_max: Option<Stats>,
    pub temperature_min: Option<Stats>,
    pub precipitation_sum: Option<Stats>,
    pub precipitation_probability_max: Option<Stats>,
    pub wind_speed_max: Option<Stats>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HourConsensus {
    pub time: String,
    pub temperature: Option<Stats>,
    pub precipitation_probability: Option<Stats>,
    pub wind_speed: Option<Stats>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub location: String,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: String,
    pub models: Vec<String>,
    pub days: Vec<DayConsensus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hourly: Option<Vec<HourConsensus>>,
}

fn fmt_stats(s: &Option<Stats>, unit: &str) -> String {
    match s {
        Some(s) => format!(
            "med {:.1}{}  media {:.1}{}  [{:.1}–{:.1}]  spread {:.1}  accordo {:.0}% ({}, {} modelli)",
            s.median,
            unit,
            s.mean,
            unit,
            s.min,
            s.max,
            s.spread,
            s.agreement * 100.0,
            s.confidence(),
            s.count
        ),
        None => "dati non disponibili".to_string(),
    }
}

pub fn print_human(report: &Report) {
    println!("ATOMS — meteo consensus");
    println!("Luogo: {} ({:.4}, {:.4}) — {}", report.location, report.latitude, report.longitude, report.timezone);
    println!("Modelli: {}", report.models.join(", "));
    println!();
    for d in &report.days {
        println!("== {} ==", format_date(&d.date));
        println!("  Temp. max:  {}", fmt_stats(&d.temperature_max, " °C"));
        println!("  Temp. min:  {}", fmt_stats(&d.temperature_min, " °C"));
        println!("  Precipitazioni: {}", fmt_stats(&d.precipitation_sum, " mm"));
        println!("  Prob. precip. max: {}", fmt_stats(&d.precipitation_probability_max, " %"));
        println!("  Vento max:  {}", fmt_stats(&d.wind_speed_max, " km/h"));
        println!();
    }
    if let Some(hours) = &report.hourly {
        println!("== Orario (consenso) ==");
        println!("{:<17} {:>10} {:>10} {:>10}", "Ora", "Temp °C", "Prob. %", "Vento km/h");
        for h in hours {
            let t = h.temperature.map(|s| format!("{:.1}", s.median)).unwrap_or_else(|| "-".into());
            let p = h
                .precipitation_probability
                .map(|s| format!("{:.0}", s.median))
                .unwrap_or_else(|| "-".into());
            let w = h
                .wind_speed
                .map(|s| format!("{:.1}", s.median))
                .unwrap_or_else(|| "-".into());
            println!("{:<17} {:>10} {:>10} {:>10}", h.time, t, p, w);
        }
    }
}

pub fn print_json(report: &Report) -> anyhow::Result<()> {
    let s = serde_json::to_string_pretty(report)?;
    println!("{s}");
    Ok(())
}
