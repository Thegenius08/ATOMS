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

/// I PNG incorporati come base64 (src/png_assets.rs) sono identici
/// ai file in web/ e vengono serviti come image/png, non come
/// index.html del fallback SPA.
#[test]
fn png_assets_match_local_files() {
    use atoms::png_assets::png_asset;
    let cases = [
        ("icons/icon-120.png", 3369),
        ("icons/icon-152.png", 4278),
        ("icons/icon-167.png", 4584),
        ("icons/icon-180.png", 5091),
        ("icons/icon-192.png", 5393),
        ("icons/icon-512.png", 15954),
        ("app-icon/icon-180.png", 61772),
        ("app-icon/icon-192.png", 68845),
        ("app-icon/icon-nav.png", 39632),
        ("app-icon/icon-512.png", 388550),
        ("splash/splash-750x1334.png", 86904),
        ("splash/splash-828x1792.png", 104320),
        ("splash/splash-1125x2436.png", 174216),
        ("splash/splash-1170x2532.png", 188881),
        ("splash/splash-1179x2556.png", 190829),
        ("splash/splash-1284x2778.png", 222525),
        ("splash/splash-1290x2796.png", 223446),
        ("apple-touch-icon.png", 1403779),
    ];
    const PNG_MAGIC: &[u8] = b"\x89PNG\r\n\x1a\n";
    for (path, size) in cases {
        let bytes = png_asset(path).unwrap_or_else(|| panic!("{path} mancante"));
        assert_eq!(bytes.len(), size, "{path}: dimensione diversa");
        assert!(bytes.starts_with(PNG_MAGIC), "{path}: non è un PNG");
        // Confronto byte per byte con il file originale in web/.
        let local = std::fs::read(format!("web/{path}")).unwrap();
        assert_eq!(bytes, local.as_slice(), "{path}: byte diversi da web/");
    }
    assert_eq!(atoms::png_assets::png_paths().len(), 18);
    assert!(png_asset("icons/non-esiste.png").is_none());
}

/// Ogni URL PNG serve il PNG vero: 200, image/png, firma PNG,
/// dimensione esatta, e MAI l'HTML del fallback SPA.
#[tokio::test]
async fn png_urls_serve_real_pngs() {
    let port = spawn_test_server().await;
    let client = reqwest::Client::new();
    let cases = [
        ("/icons/icon-120.png", 3369),
        ("/icons/icon-152.png", 4278),
        ("/icons/icon-167.png", 4584),
        ("/icons/icon-180.png", 5091),
        ("/icons/icon-192.png", 5393),
        ("/icons/icon-512.png", 15954),
        ("/app-icon/icon-180.png", 61772),
        ("/app-icon/icon-192.png", 68845),
        ("/app-icon/icon-nav.png", 39632),
        ("/app-icon/icon-512.png", 388550),
        ("/splash/splash-750x1334.png", 86904),
        ("/splash/splash-828x1792.png", 104320),
        ("/splash/splash-1125x2436.png", 174216),
        ("/splash/splash-1170x2532.png", 188881),
        ("/splash/splash-1179x2556.png", 190829),
        ("/splash/splash-1284x2778.png", 222525),
        ("/splash/splash-1290x2796.png", 223446),
        ("/apple-touch-icon.png", 1403779),
    ];
    for (path, size) in cases {
        let resp = client
            .get(format!("http://127.0.0.1:{port}{path}"))
            .send()
            .await
            .unwrap();
        assert!(resp.status().is_success(), "{path}: {}", resp.status());
        assert!(
            resp.headers()["content-type"]
                .to_str()
                .unwrap()
                .contains("image/png"),
            "{path}: {:?}",
            resp.headers()["content-type"]
        );
        let body = resp.bytes().await.unwrap();
        assert_eq!(body.len(), size, "{path}: dimensione diversa");
        assert!(body.starts_with(b"\x89PNG\r\n\x1a\n"), "{path}: non è un PNG");
        assert!(
            !body.windows(6).any(|w| w == b"Aliseo"),
            "{path}: servito HTML invece del PNG"
        );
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
