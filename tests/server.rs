use atoms::server::{parse_days, parse_hourly, parse_models};

#[test]
fn query_parsing_defaults() {
    assert_eq!(parse_days(None).unwrap(), 3);
    assert!(parse_days(Some(9)).is_err());
    assert_eq!(parse_models(None).len(), 4);
    assert!(parse_hourly(Some("1")));
    assert!(!parse_hourly(None));
}

/// Smoke test del server: solo /health, in locale, senza chiamate
/// a Open-Meteo (la rotta non tocca la rete esterna).
#[tokio::test]
async fn health_endpoint_responds() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, atoms::server::app())
            .await
            .unwrap();
    });
    // Piccola attesa per l'avvio del listener.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let resp = reqwest::get(format!("http://127.0.0.1:{port}/health"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["status"], "ok");
}
