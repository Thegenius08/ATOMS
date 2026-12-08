use serde::Serialize;
use std::collections::BTreeMap;

/// Statistiche di consenso per un valore raccolto tra più modelli.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stats {
    pub median: f64,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    /// max - min
    pub spread: f64,
    /// 1 - spread / scala, limitato a 0..=1. 1 = modelli in pieno accordo.
    pub agreement: f64,
    pub count: usize,
}

impl Stats {
    /// Etichetta di confidenza derivata dall'accordo.
    pub fn confidence(&self) -> &'static str {
        confidence_label(self.agreement)
    }
}

pub fn confidence_label(agreement: f64) -> &'static str {
    if agreement >= 0.8 {
        "alta"
    } else if agreement >= 0.5 {
        "media"
    } else {
        "bassa"
    }
}

/// Mediana di una lista (non modifica l'input). `None` se vuota.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v: Vec<f64> = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n % 2 == 1 {
        Some(v[n / 2])
    } else {
        Some((v[n / 2 - 1] + v[n / 2]) / 2.0)
    }
}

pub fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

/// Consenso su un insieme di valori (uno per modello).
///
/// `scale` è la scala di riferimento per l'accordo: lo spread viene
/// confrontato con questa scala (es. 10 °C per le temperature,
/// 50 punti % per la probabilità di precipitazione, 20 km/h per il vento).
/// `agreement = clamp(1 - spread / scale, 0, 1)`.
pub fn consensus(values: &[f64], scale: f64) -> Option<Stats> {
    let med = median(values)?;
    let m = mean(values)?;
    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let spread = max - min;
    let agreement = if scale > 0.0 {
        (1.0 - spread / scale).clamp(0.0, 1.0)
    } else {
        1.0
    };
    Some(Stats {
        median: med,
        mean: m,
        min,
        max,
        spread,
        agreement,
        count: values.len(),
    })
}

/// Estrae, per un dato indice temporale, i valori di una variabile base
/// da una mappa `chiave -> serie` come quella restituita da Open-Meteo.
///
/// Con 2+ modelli le chiavi sono suffissate col nome del modello
/// (es. `temperature_2m_max_ecmwf_ifs025`); con un solo modello la
/// chiave è la variabile base senza suffisso. Se la chiave suffissata
/// manca, si ripiega sulla chiave base. I valori nulli vengono saltati.
pub fn extract_model_values(
    series: &BTreeMap<String, Vec<Option<f64>>>,
    base: &str,
    models: &[String],
    idx: usize,
) -> Vec<f64> {
    let mut out = Vec::new();
    for model in models {
        let suffixed = format!("{base}_{model}");
        let key = if series.contains_key(&suffixed) {
            suffixed
        } else {
            base.to_string()
        };
        if let Some(values) = series.get(&key) {
            if let Some(Some(v)) = values.get(idx) {
                out.push(*v);
            }
        }
    }
    out
}

/// Consenso per una variabile base a un dato indice, direttamente dalla mappa.
pub fn consensus_for(
    series: &BTreeMap<String, Vec<Option<f64>>>,
    base: &str,
    models: &[String],
    idx: usize,
    scale: f64,
) -> Option<Stats> {
    let values = extract_model_values(series, base, models, idx);
    consensus(&values, scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_odd() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    }

    #[test]
    fn median_even() {
        assert_eq!(median(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
    }

    #[test]
    fn median_empty() {
        assert_eq!(median(&[]), None);
    }

    #[test]
    fn median_single() {
        assert_eq!(median(&[7.5]), Some(7.5));
    }

    #[test]
    fn consensus_basic() {
        let s = consensus(&[10.0, 12.0, 14.0], 10.0).unwrap();
        assert_eq!(s.median, 12.0);
        assert_eq!(s.mean, 12.0);
        assert_eq!(s.min, 10.0);
        assert_eq!(s.max, 14.0);
        assert_eq!(s.spread, 4.0);
        assert!((s.agreement - 0.6).abs() < 1e-9);
        assert_eq!(s.count, 3);
        assert_eq!(s.confidence(), "media");
    }

    #[test]
    fn consensus_perfect_agreement() {
        let s = consensus(&[5.0, 5.0, 5.0], 10.0).unwrap();
        assert_eq!(s.spread, 0.0);
        assert_eq!(s.agreement, 1.0);
        assert_eq!(s.confidence(), "alta");
    }

    #[test]
    fn consensus_empty_is_none() {
        assert_eq!(consensus(&[], 10.0), None);
    }

    #[test]
    fn consensus_agreement_clamped() {
        let s = consensus(&[0.0, 100.0], 10.0).unwrap();
        assert_eq!(s.agreement, 0.0);
        assert_eq!(s.confidence(), "bassa");
    }

    #[test]
    fn extract_with_suffixed_keys() {
        let mut series: BTreeMap<String, Vec<Option<f64>>> = BTreeMap::new();
        series.insert(
            "temperature_2m_max_ecmwf_ifs025".into(),
            vec![Some(20.0), Some(21.0)],
        );
        series.insert(
            "temperature_2m_max_gfs_seamless".into(),
            vec![Some(22.0), None],
        );
        let models = vec!["ecmwf_ifs025".into(), "gfs_seamless".into()];
        assert_eq!(
            extract_model_values(&series, "temperature_2m_max", &models, 0),
            vec![20.0, 22.0]
        );
        // idx 1: il valore null di GFS viene saltato
        assert_eq!(
            extract_model_values(&series, "temperature_2m_max", &models, 1),
            vec![21.0]
        );
    }

    #[test]
    fn extract_single_model_no_suffix() {
        let mut series: BTreeMap<String, Vec<Option<f64>>> = BTreeMap::new();
        series.insert("temperature_2m_max".into(), vec![Some(19.0)]);
        let models = vec!["ecmwf_ifs025".into()];
        assert_eq!(
            extract_model_values(&series, "temperature_2m_max", &models, 0),
            vec![19.0]
        );
    }
}
