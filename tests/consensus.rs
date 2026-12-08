use atoms::consensus::{consensus, consensus_for, extract_model_values, median};
use atoms::openmeteo::parse_forecast;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn median_odd_and_even() {
    assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    assert_eq!(median(&[1.0, 2.0, 3.0, 4.0]), Some(2.5));
}

#[test]
fn median_empty_is_none() {
    assert_eq!(median(&[]), None);
}

#[test]
fn consensus_aggregation() {
    let s = consensus(&[10.0, 12.0, 14.0], 10.0).unwrap();
    assert_eq!(s.median, 12.0);
    assert_eq!(s.mean, 12.0);
    assert_eq!(s.spread, 4.0);
    assert!((s.agreement - 0.6).abs() < 1e-9);
    assert_eq!(s.count, 3);
}

#[test]
fn parsing_sample_openmeteo_payload_with_suffixed_keys() {
    // Payload ridotto ma realistico: 2 modelli, chiavi suffissate.
    let payload = json!({
        "latitude": 45.4642,
        "longitude": 9.19,
        "timezone": "Europe/Rome",
        "daily": {
            "time": ["2026-12-08", "2026-12-09"],
            "temperature_2m_max_ecmwf_ifs025": [12.0, 13.5],
            "temperature_2m_max_gfs_seamless": [14.0, 12.5],
            "temperature_2m_min_ecmwf_ifs025": [5.0, 6.0],
            "temperature_2m_min_gfs_seamless": [4.0, 7.0],
            "precipitation_sum_ecmwf_ifs025": [0.0, 2.0],
            "precipitation_sum_gfs_seamless": [null, 1.0]
        },
        "hourly": {
            "time": ["2026-12-08T00:00", "2026-12-08T01:00"],
            "temperature_2m_ecmwf_ifs025": [8.0, 7.5],
            "temperature_2m_gfs_seamless": [9.0, 8.0]
        }
    });

    let f = parse_forecast(&payload).unwrap();
    assert_eq!(f.latitude, 45.4642);
    assert_eq!(f.timezone, "Europe/Rome");
    assert_eq!(f.daily_time, vec!["2026-12-08", "2026-12-09"]);
    assert!(f.daily.contains_key("temperature_2m_max_ecmwf_ifs025"));

    let models = vec!["ecmwf_ifs025".to_string(), "gfs_seamless".to_string()];
    let day0 = consensus_for(&f.daily, "temperature_2m_max", &models, 0, 10.0).unwrap();
    assert_eq!(day0.median, 13.0);
    assert_eq!(day0.count, 2);
    assert_eq!(day0.spread, 2.0);

    // Precipitazioni giorno 0: GFS è null -> conta solo ECMWF.
    let precip0 = consensus_for(&f.daily, "precipitation_sum", &models, 0, 10.0).unwrap();
    assert_eq!(precip0.count, 1);
    assert_eq!(precip0.median, 0.0);

    let hour0 = consensus_for(&f.hourly, "temperature_2m", &models, 0, 10.0).unwrap();
    assert_eq!(hour0.median, 8.5);

    // Estrazione diretta
    let mut series: BTreeMap<String, Vec<Option<f64>>> = BTreeMap::new();
    series.insert(
        "temperature_2m_max_ecmwf_ifs025".into(),
        vec![Some(12.0)],
    );
    assert_eq!(
        extract_model_values(&series, "temperature_2m_max", &models[..1], 0),
        vec![12.0]
    );
}

#[test]
fn parsing_single_model_payload_without_suffix() {
    let payload = json!({
        "latitude": 41.9,
        "longitude": 12.5,
        "timezone": "Europe/Rome",
        "daily": {
            "time": ["2026-12-08"],
            "temperature_2m_max": [15.0],
            "temperature_2m_min": [6.0]
        },
        "hourly": { "time": [] }
    });
    let f = parse_forecast(&payload).unwrap();
    let models = vec!["ecmwf_ifs025".to_string()];
    let s = consensus_for(&f.daily, "temperature_2m_max", &models, 0, 10.0).unwrap();
    assert_eq!(s.median, 15.0);
    assert_eq!(s.count, 1);
    assert_eq!(s.agreement, 1.0);
}
