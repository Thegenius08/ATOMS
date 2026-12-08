use crate::output::Report;
use crate::report::build_report;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Json};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;

/// Coordinate di default (Milano) usate quando la richiesta web
/// non indica né città né lat/lon: la homepage non deve mai dare 500.
pub const DEFAULT_CITY: &str = "Milano";
pub const DEFAULT_LAT: f64 = 45.4642;
pub const DEFAULT_LON: f64 = 9.19;
pub const DEFAULT_MODELS: &str =
    "ecmwf_ifs025,gfs_seamless,icon_seamless,meteofrance_seamless";

/// Parametri di query condivisi da `/` e `/api/consensus`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ConsensusQuery {
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub days: Option<u8>,
    pub models: Option<String>,
    /// Accettato come "1", "true", "yes", "on" (anche senza valore).
    pub hourly: Option<String>,
}

/// Giorni validati: 1-7, default 3. Errore leggibile se fuori intervallo.
pub fn parse_days(days: Option<u8>) -> Result<u8, String> {
    match days {
        None => Ok(3),
        Some(d) if (1..=7).contains(&d) => Ok(d),
        Some(d) => Err(format!("days deve essere tra 1 e 7 (ricevuto {d})")),
    }
}

/// Modelli dalla query, o i 4 di default. Mai vuoto.
pub fn parse_models(models: Option<&str>) -> Vec<String> {
    let raw = models.unwrap_or(DEFAULT_MODELS);
    let mut out: Vec<String> = Vec::new();
    for m in raw.split(',') {
        let m = m.trim().to_string();
        if !m.is_empty() && !out.contains(&m) {
            out.push(m);
        }
    }
    if out.is_empty() {
        out = DEFAULT_MODELS
            .split(',')
            .map(|s| s.to_string())
            .collect();
    }
    out
}

pub fn parse_hourly(hourly: Option<&str>) -> bool {
    match hourly {
        None => false,
        Some(s) => {
            let s = s.to_ascii_lowercase();
            s.is_empty() || s == "1" || s == "true" || s == "yes" || s == "on"
        }
    }
}

/// Escape HTML minimale per i valori inseriti dall'utente (nome città).
pub fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn fmt_stat(v: &Option<crate::consensus::Stats>, unit: &str) -> String {
    match v {
        Some(s) => format!(
            "{:.1}{} (accordo {:.0}%)",
            s.median,
            unit,
            s.agreement * 100.0
        ),
        None => "—".to_string(),
    }
}

fn render_home(report: &Report, q: &ConsensusQuery, days: u8) -> String {
    let city_value = q
        .city
        .clone()
        .unwrap_or_else(|| DEFAULT_CITY.to_string());
    let mut rows = String::new();
    for d in &report.days {
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            html_escape(&d.date),
            fmt_stat(&d.temperature_max, " °C"),
            fmt_stat(&d.temperature_min, " °C"),
            fmt_stat(&d.precipitation_sum, " mm"),
            fmt_stat(&d.precipitation_probability_max, " %"),
            fmt_stat(&d.wind_speed_max, " km/h"),
        ));
    }
    let api_link = format!(
        "/api/consensus?city={}&days={}",
        urlencoding(&city_value),
        days
    );
    format!(
        r#"<!DOCTYPE html>
<html lang="it"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>ATOMS — meteo consensus</title>
<style>body{{font-family:system-ui,sans-serif;max-width:900px;margin:2rem auto;padding:0 1rem;color:#111}}table{{border-collapse:collapse;width:100%}}th,td{{border:1px solid #ccc;padding:.4rem;text-align:left}}th{{background:#f0f0f0}}form{{margin:1rem 0;display:flex;gap:.5rem;flex-wrap:wrap}}input,select,button{{padding:.5rem;font-size:1rem}}</style>
</head><body>
<h1>ATOMS — meteo consensus</h1>
<p>Confronto tra più modelli Open-Meteo (ECMWF, GFS, ICON, Météo-France) e consenso per giorno.</p>
<form method="get" action="/">
<label>Città <input type="text" name="city" value="{}"></label>
<label>Giorni <select name="days">{}</select></label>
<button type="submit">Vedi previsione</button>
</form>
<h2>{} ({:.4}, {:.4}) — {}</h2>
<p>Modelli: {}</p>
<table><tr><th>Data</th><th>Temp. max (mediana)</th><th>Temp. min (mediana)</th><th>Precipitazioni</th><th>Prob. precip. max</th><th>Vento max</th></tr>
{}
</table>
<p><a href="{}">Vedi come JSON</a> · <a href="/health">health</a> · <a href="/api/consensus?city={}&amp;days={}">API</a></p>
</body></html>"#,
        html_escape(&city_value),
        (1..=7)
            .map(|d| format!(
                "<option value=\"{d}\"{}>{d}</option>",
                if d == days { " selected" } else { "" }
            ))
            .collect::<String>(),
        html_escape(&report.location),
        report.latitude,
        report.longitude,
        html_escape(&report.timezone),
        html_escape(&report.models.join(", ")),
        rows,
        api_link,
        urlencoding(&city_value),
        days,
    )
}

fn urlencoding(s: &str) -> String {
    // Codifica minima per i link: spazi e caratteri non sicuri.
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn index(Query(q): Query<ConsensusQuery>) -> impl IntoResponse {
    let days = match parse_days(q.days) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Html(format!("<h1>ATOMS</h1><p>{}</p>", html_escape(&e))),
            )
                .into_response();
        }
    };
    let models = parse_models(q.models.as_deref());
    let hourly = parse_hourly(q.hourly.as_deref());
    // Default Milano se non indicata né città né coordinate.
    let (city, lat, lon) = match (&q.city, q.lat, q.lon) {
        (Some(c), _, _) => (Some(c.as_str()), None, None),
        (None, Some(lat), Some(lon)) => (None, Some(lat), Some(lon)),
        _ => (Some(DEFAULT_CITY), None, None),
    };
    match build_report(city, lat, lon, days, &models, hourly).await {
        Ok(report) => (StatusCode::OK, Html(render_home(&report, &q, days))).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Html(format!(
                "<h1>ATOMS</h1><p>Previsione non disponibile al momento: {}</p><p><a href=\"/\">Torna alla home</a></p>",
                html_escape(&e.to_string())
            )),
        )
            .into_response(),
    }
}

async fn api_consensus(
    Query(q): Query<ConsensusQuery>,
) -> impl IntoResponse {
    let days = match parse_days(q.days) {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": e })),
            )
                .into_response();
        }
    };
    // Validazione coordinate: se una sola è presente, è un errore.
    if q.city.is_none() && (q.lat.is_some() ^ q.lon.is_some()) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "serve lat e lon insieme, oppure city"
            })),
        )
            .into_response();
    }
    if q.city.is_some() && q.lat.is_some() && q.lon.is_some() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "usa city oppure lat/lon, non entrambi"
            })),
        )
            .into_response();
    }
    let models = parse_models(q.models.as_deref());
    let hourly = parse_hourly(q.hourly.as_deref());
    // Default Milano se non indicata né città né coordinate.
    let (city, lat, lon) = match (&q.city, q.lat, q.lon) {
        (Some(c), _, _) => (Some(c.as_str()), None, None),
        (None, Some(lat), Some(lon)) => (None, Some(lat), Some(lon)),
        _ => (Some(DEFAULT_CITY), None, None),
    };
    match build_report(city, lat, lon, days, &models, hourly).await {
        Ok(report) => (StatusCode::OK, Json(report)).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub fn app() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/health", get(health))
        .route("/api/consensus", get(api_consensus))
}

/// Avvia il server HTTP su 0.0.0.0:port.
pub async fn run(port: u16) -> anyhow::Result<()> {
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    axum::serve(listener, app()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_days_default_and_range() {
        assert_eq!(parse_days(None).unwrap(), 3);
        assert_eq!(parse_days(Some(1)).unwrap(), 1);
        assert_eq!(parse_days(Some(7)).unwrap(), 7);
        assert!(parse_days(Some(0)).is_err());
        assert!(parse_days(Some(8)).is_err());
    }

    #[test]
    fn parse_models_default_and_dedup() {
        assert_eq!(parse_models(None).len(), 4);
        assert_eq!(
            parse_models(Some("ecmwf_ifs025, gfs_seamless,ecmwf_ifs025")),
            vec!["ecmwf_ifs025".to_string(), "gfs_seamless".to_string()]
        );
        assert_eq!(parse_models(Some(",,,")).len(), 4);
    }

    #[test]
    fn parse_hourly_values() {
        assert!(parse_hourly(Some("1")));
        assert!(parse_hourly(Some("true")));
        assert!(parse_hourly(Some("on")));
        assert!(!parse_hourly(Some("0")));
        assert!(!parse_hourly(Some("false")));
        assert!(!parse_hourly(None));
    }

    #[test]
    fn html_escape_blocks_markup() {
        assert_eq!(
            html_escape("<script>alert(\"x\")</script>"),
            "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;"
        );
    }

    #[test]
    fn default_city_is_milano() {
        assert_eq!(DEFAULT_CITY, "Milano");
        assert!((DEFAULT_LAT - 45.4642).abs() < 1e-9);
        assert!((DEFAULT_LON - 9.19).abs() < 1e-9);
    }
}
