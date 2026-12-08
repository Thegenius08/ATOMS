//! Logica meteo presentazionale: codici WMO, allerte derivate dai dati,
//! punteggio di confidenza, etichette UV/AQI, bussola del vento.
//!
//! Niente viene inventato: le allerte derivano solo dai dati Open-Meteo
//! scaricati (minime, visibilità, raffiche, probabilità di pioggia).

use crate::consensus::Stats;
use serde::Serialize;

/// (emoji, testo italiano) per un codice WMO.
pub fn weather_code_info(code: i64) -> (&'static str, &'static str) {
    match code {
        0 => ("☀️", "Sereno"),
        1 => ("🌤️", "Prevalentemente sereno"),
        2 => ("⛅", "Parzialmente nuvoloso"),
        3 => ("☁️", "Nuvoloso"),
        45 | 48 => ("🌫️", "Nebbia"),
        51 => ("🌦️", "Pioviggine leggera"),
        53 => ("🌦️", "Pioviggine"),
        55 => ("🌦️", "Pioviggine intensa"),
        56 | 57 => ("🌦️", "Pioviggine gelata"),
        61 => ("🌧️", "Pioggia leggera"),
        63 => ("🌧️", "Pioggia"),
        65 => ("🌧️", "Pioggia intensa"),
        66 | 67 => ("🌧️", "Pioggia gelata"),
        71 => ("🌨️", "Neve leggera"),
        73 => ("🌨️", "Neve"),
        75 => ("🌨️", "Neve intensa"),
        77 => ("🌨️", "Granuli di neve"),
        80 => ("🌧️", "Rovesci leggeri"),
        81 => ("🌧️", "Rovesci"),
        82 => ("🌧️", "Rovesci violenti"),
        85 | 86 => ("🌨️", "Rovesci di neve"),
        95 => ("⛈️", "Temporale"),
        96 | 99 => ("⛈️", "Temporale con grandine"),
        _ => ("🌡️", "Condizione non nota"),
    }
}

pub fn weather_code_text(code: i64) -> &'static str {
    weather_code_info(code).1
}

pub fn weather_code_emoji(code: i64) -> &'static str {
    weather_code_info(code).0
}

/// Direzione in gradi -> punto cardinale italiano (N, NE, E, SE, S, SO, O, NO).
pub fn wind_compass(deg: f64) -> &'static str {
    let dirs = ["N", "NE", "E", "SE", "S", "SO", "O", "NO"];
    let idx = ((deg + 22.5) / 45.0).floor() as usize % 8;
    dirs[idx]
}

/// Etichetta UV (indice 0-11+).
pub fn uv_label(uv: f64) -> (&'static str, &'static str) {
    if uv < 3.0 {
        ("Basso", "Nessuna protezione necessaria.")
    } else if uv < 6.0 {
        ("Moderato", "Usa occhiali da sole e crema solare se esposto a lungo.")
    } else if uv < 8.0 {
        ("Alto", "Proteggiti: crema solare, cappello e occhiali.")
    } else if uv < 11.0 {
        ("Molto alto", "Evita il sole nelle ore centrali.")
    } else {
        ("Estremo", "Resta all'ombra: rischio molto alto.")
    }
}

/// Etichetta AQI europeo (0-100+).
pub fn aqi_label(aqi: f64) -> (&'static str, &'static str) {
    if aqi <= 20.0 {
        ("Buona", "Qualità dell'aria buona.")
    } else if aqi <= 40.0 {
        ("Discreta", "Qualità dell'aria discreta.")
    } else if aqi <= 60.0 {
        ("Moderata", "Qualità dell'aria moderata.")
    } else if aqi <= 80.0 {
        ("Scadente", "Riduci l'attività fisica prolungata all'aperto.")
    } else if aqi <= 100.0 {
        ("Pessima", "Evita attività fisica intensa all'aperto.")
    } else {
        ("Molto pessima", "Resta in casa se possibile.")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Alert {
    pub level: String,
    pub title: String,
    pub time: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Confidence {
    pub score: i64,
    pub label: String,
    /// Dispersione media in °C (spread medio di max/min).
    pub dispersion: f64,
    pub risk: String,
    /// Accordo medio 0..1.
    pub agreement: f64,
}

/// Punteggio di confidenza 0-100 dall'accordo medio delle temperature.
/// `agreements` sono gli accordi (0..1) di max/min per giorno.
pub fn confidence_score(agreements: &[f64]) -> Confidence {
    if agreements.is_empty() {
        return Confidence {
            score: 0,
            label: "Sconosciuta".to_string(),
            dispersion: 0.0,
            risk: "Sconosciuto".to_string(),
            agreement: 0.0,
        };
    }
    let agreement = agreements.iter().sum::<f64>() / agreements.len() as f64;
    let score = (agreement * 100.0).round() as i64;
    let label = if score >= 80 {
        "Alta"
    } else if score >= 60 {
        "Media"
    } else if score >= 40 {
        "Bassa"
    } else {
        "Molto bassa"
    };
    let risk = if score >= 80 {
        "Basso"
    } else if score >= 60 {
        "Moderato"
    } else {
        "Moderato"
    };
    Confidence {
        score,
        label: label.to_string(),
        dispersion: 0.0,
        risk: risk.to_string(),
        agreement,
    }
}

/// Allerte derivate dai dati (nessuna allerta inventata).
/// - Gelate: minima del giorno <= 0°C
/// - Nebbia: visibilità oraria < 1000 m oppure umidità >= 95%
/// - Vento forte: raffiche max >= 50 km/h
/// - Pioggia probabile: probabilità max >= 70%
pub fn derive_alerts(
    day_min: &[Option<Stats>],
    day_dates: &[String],
    day_precip_prob: &[Option<Stats>],
    day_gusts: &[Option<Stats>],
    min_visibility_m: Option<f64>,
    max_humidity: Option<f64>,
) -> Vec<Alert> {
    let mut out: Vec<Alert> = Vec::new();
    for (i, min_s) in day_min.iter().enumerate() {
        if let Some(s) = min_s {
            if s.median <= 0.0 {
                let date = day_dates.get(i).cloned().unwrap_or_default();
                out.push(Alert {
                    level: "GIALLA".to_string(),
                    title: "Gelate notturne".to_string(),
                    time: date.clone(),
                    description: format!(
                        "Minime fino a {:.0}°C. Possibile ghiaccio su strade e marciapiedi.",
                        s.median
                    ),
                });
                break; // una sola allerta gelate (primo giorno)
            }
        }
    }
    if let Some(v) = min_visibility_m {
        if v < 1000.0 {
            out.push(Alert {
                level: "GIALLA".to_string(),
                title: "Nebbia fitta".to_string(),
                time: "mattina".to_string(),
                description: format!(
                    "Visibilità ridotta fino a {:.0} m. Usa i fendinebbia.",
                    v
                ),
            });
        }
    } else if let Some(h) = max_humidity {
        if h >= 95.0 {
            out.push(Alert {
                level: "GIALLA".to_string(),
                title: "Nebbia fitta".to_string(),
                time: "mattina".to_string(),
                description: "Umidità molto alta, possibile formazione di nebbia e brina.".to_string(),
            });
        }
    }
    for (i, g) in day_gusts.iter().enumerate() {
        if let Some(s) = g {
            if s.median >= 50.0 {
                let date = day_dates.get(i).cloned().unwrap_or_default();
                out.push(Alert {
                    level: "GIALLA".to_string(),
                    title: "Vento forte".to_string(),
                    time: date,
                    description: format!("Raffiche fino a {:.0} km/h.", s.median),
                });
                break;
            }
        }
    }
    for (i, p) in day_precip_prob.iter().enumerate() {
        if let Some(s) = p {
            if s.median >= 70.0 {
                let date = day_dates.get(i).cloned().unwrap_or_default();
                out.push(Alert {
                    level: "GIALLA".to_string(),
                    title: "Pioggia probabile".to_string(),
                    time: date,
                    description: format!(
                        "Probabilità di precipitazioni fino a {:.0}%.",
                        s.median
                    ),
                });
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consensus::consensus;

    #[test]
    fn code_mapping_covers_main_codes() {
        assert_eq!(weather_code_text(0), "Sereno");
        assert_eq!(weather_code_text(2), "Parzialmente nuvoloso");
        assert_eq!(weather_code_text(45), "Nebbia");
        assert_eq!(weather_code_text(61), "Pioggia leggera");
        assert_eq!(weather_code_text(71), "Neve leggera");
        assert_eq!(weather_code_text(95), "Temporale");
        assert_eq!(weather_code_emoji(0), "☀️");
    }

    #[test]
    fn compass_points() {
        assert_eq!(wind_compass(0.0), "N");
        assert_eq!(wind_compass(90.0), "E");
        assert_eq!(wind_compass(180.0), "S");
        assert_eq!(wind_compass(270.0), "O");
        assert_eq!(wind_compass(310.0), "NO");
        assert_eq!(wind_compass(359.0), "N");
    }

    #[test]
    fn uv_and_aqi_labels() {
        assert_eq!(uv_label(1.5).0, "Basso");
        assert_eq!(uv_label(4.0).0, "Moderato");
        assert_eq!(uv_label(9.0).0, "Molto alto");
        assert_eq!(aqi_label(15.0).0, "Buona");
        assert_eq!(aqi_label(74.0).0, "Scadente");
    }

    #[test]
    fn confidence_from_agreement() {
        let c = confidence_score(&[0.9, 0.85]);
        assert_eq!(c.score, 88);
        assert_eq!(c.label, "Alta");
        let c2 = confidence_score(&[0.38, 0.5]);
        assert_eq!(c2.label, "Bassa");
        assert!(confidence_score(&[]).score == 0);
    }

    #[test]
    fn alerts_frost_and_wind() {
        let frost = consensus(&[-2.0, -3.0], 10.0);
        let alerts = derive_alerts(
            &[frost],
            &["2026-12-08".to_string()],
            &[None],
            &[consensus(&[60.0, 55.0], 20.0)],
            None,
            None,
        );
        assert!(alerts.iter().any(|a| a.title == "Gelate notturne"));
        assert!(alerts.iter().any(|a| a.title == "Vento forte"));
    }

    #[test]
    fn alerts_none_when_mild() {
        let alerts = derive_alerts(
            &[consensus(&[5.0, 6.0], 10.0)],
            &["2026-12-08".to_string()],
            &[consensus(&[10.0, 20.0], 50.0)],
            &[consensus(&[10.0, 12.0], 20.0)],
            Some(10000.0),
            Some(60.0),
        );
        assert!(alerts.is_empty());
    }

    #[test]
    fn alerts_fog_from_low_visibility() {
        let alerts = derive_alerts(&[None], &[], &[None], &[None], Some(500.0), None);
        assert!(alerts.iter().any(|a| a.title == "Nebbia fitta"));
    }
}
