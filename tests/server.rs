use atoms::server::{parse_days, parse_days_web, parse_hourly, parse_models};

#[test]
fn query_parsing_defaults() {
    assert_eq!(parse_days(None).unwrap(), 3);
    assert!(parse_days(Some(11)).is_err());
    assert_eq!(parse_days_web(None).unwrap(), 10);
    assert_eq!(parse_models(None).len(), 21);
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

/// /api/search con query troppo corta restituisce risultati vuoti
/// senza chiamare il geocoding.
#[tokio::test]
async fn search_short_query_returns_empty() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, atoms::server::app())
            .await
            .unwrap();
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let resp = reqwest::get(format!("http://127.0.0.1:{port}/api/search?q=x"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["results"], serde_json::json!([]));
}

/// Il frontend Aliseo è incorporato nel binario (rust-embed): esiste
/// anche senza nessuna directory web/ a runtime e senza dipendere
/// dalla working directory.
#[test]
fn aliseo_frontend_embedded() {
    use atoms::server::embedded_asset;
    let index = String::from_utf8(embedded_asset("index.html").unwrap()).unwrap();
    assert!(index.contains("Aliseo"));
    assert!(index.contains("assets/index-DjNNk7uC.js"));
    for path in [
        "assets/index-DjNNk7uC.js",
        "assets/index--7aucGLH.css",
        "assets/SearchSheet-CpNxQXtg.js",
        "assets/WeatherMap-Dbve33jS.js",
        "assets/SettingsSheet-BXu9mQ-M.js",
        "manifest.json",
        "sw.js",
    ] {
        assert!(!embedded_asset(path).unwrap().is_empty(), "{path} vuoto");
    }
    // I PNG sono esclusi di proposito (non sono su GitHub).
    assert!(embedded_asset("icons/icon-512.png").is_none());
    assert!(embedded_asset("apple-touch-icon.png").is_none());
    // L'embedding non dipende dal filesystem: i file ci sono anche
    // se la working directory non contiene web/.
    let files = atoms::server::embedded_files();
    assert!(files.iter().any(|f| f == "index.html"));
    assert!(files.iter().any(|f| f == "assets/index-DjNNk7uC.js"));
}

async fn spawn_test_server() -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, atoms::server::app()).await.unwrap();
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    port
}

/// GET / serve il frontend Aliseo (non più la pagina Rust).
#[tokio::test]
async fn root_serves_aliseo_frontend() {
    let port = spawn_test_server().await;
    let resp = reqwest::get(format!("http://127.0.0.1:{port}/"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(resp.headers()["content-type"]
        .to_str()
        .unwrap()
        .contains("text/html"));
    let body = resp.text().await.unwrap();
    assert!(body.contains("Aliseo"));
    assert!(body.contains("assets/index-DjNNk7uC.js"));
    // La pagina Rust non c'è più: niente hero renderizzato dal server.
    assert!(!body.contains("Forecast Confidence"));
}

/// Asset JS/CSS e lazy chunk serviti con content-type corretto.
#[tokio::test]
async fn static_assets_served() {
    let port = spawn_test_server().await;
    let client = reqwest::Client::new();
    for (path, ct) in [
        ("/assets/index-DjNNk7uC.js", "javascript"),
        ("/assets/index--7aucGLH.css", "text/css"),
        ("/assets/SearchSheet-CpNxQXtg.js", "javascript"),
        ("/assets/WeatherMap-Dbve33jS.js", "javascript"),
        ("/assets/SettingsSheet-BXu9mQ-M.js", "javascript"),
        ("/assets/ForecastCharts-Ku_yaQg4.js", "javascript"),
        ("/manifest.json", "json"),
        ("/sw.js", "javascript"),
    ] {
        let resp = client
            .get(format!("http://127.0.0.1:{port}{path}"))
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success(), "{path}: {}", resp.status());
        assert!(
            resp.headers()["content-type"].to_str().unwrap().contains(ct),
            "{path}: {:?}",
            resp.headers()["content-type"]
        );
        assert!(!resp.bytes().await.unwrap().is_empty(), "{path} vuoto");
    }
}

/// Fallback SPA: percorso sconosciuto -> index.html; /api/* -> 404 JSON.
#[tokio::test]
async fn spa_fallback_serves_index() {
    let port = spawn_test_server().await;
    let resp = reqwest::get(format!("http://127.0.0.1:{port}/una-rotta-qualsiasi"))
        .await
        .unwrap();
    assert!(resp.status().is_success());
    assert!(resp.text().await.unwrap().contains("Aliseo"));
    let resp = reqwest::get(format!("http://127.0.0.1:{port}/api/inesistente"))
        .await
        .unwrap();
    assert_eq!(resp.status(), reqwest::StatusCode::NOT_FOUND);
}
