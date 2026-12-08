//! PNG originali Aliseo (icone, splash, apple-touch-icon) incorporati
//! nel binario come stringhe base64.
//!
//! Perché base64 in sorgente Rust e non file binari: il connettore
//! GitHub rifiuta i contenuti binari, quindi i PNG di `web/` non sono
//! mai stati caricati nel repository e non esistono nella build
//! Vercel. Senza di essi il server serviva `index.html` anche per
//! `/icons/icon-512.png` ecc. (fallback SPA), quindi favicon,
//! apple-touch-icon, icone PWA e splash erano rotti su ATOMS mentre
//! su Aliseo sono PNG veri. Qui i byte sono testo UTF-8 normale,
//! caricabile con un push di file di testo; a runtime vengono
//! decodificati una sola volta (LazyLock) e serviti come `image/png`
//! agli URL originali, prima del fallback SPA. I file `.rs` in
//! `src/png_data/` sono generati dai PNG in `web/` e non vanno
//! modificati a mano; i file Aliseo (`index.html`, JS, CSS,
//! `manifest.json`) non sono toccati.

#[path = "png_data/icons.rs"]
mod icons;
#[path = "png_data/appicon_small.rs"]
mod appicon_small;
#[path = "png_data/appicon_512.rs"]
mod appicon_512;
#[path = "png_data/splash_a.rs"]
mod splash_a;
#[path = "png_data/splash_b.rs"]
mod splash_b;
#[path = "png_data/splash_c.rs"]
mod splash_c;
#[path = "png_data/apple_0.rs"]
mod apple_0;
#[path = "png_data/apple_1.rs"]
mod apple_1;
#[path = "png_data/apple_2.rs"]
mod apple_2;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use std::collections::HashMap;
use std::sync::LazyLock;

fn decode(b64: &str) -> Vec<u8> {
    B64.decode(b64).expect("base64 PNG non valido")
}

static PNGS: LazyLock<HashMap<&'static str, Vec<u8>>> = LazyLock::new(|| {
    let mut m: HashMap<&'static str, Vec<u8>> = HashMap::new();
    let mut add = |path: &'static str, b64: &str| {
        m.insert(path, decode(b64));
    };
    add("icons/icon-120.png", icons::ICON_120);
    add("icons/icon-152.png", icons::ICON_152);
    add("icons/icon-167.png", icons::ICON_167);
    add("icons/icon-180.png", icons::ICON_180);
    add("icons/icon-192.png", icons::ICON_192);
    add("icons/icon-512.png", icons::ICON_512);
    add("app-icon/icon-180.png", appicon_small::APPICON_180);
    add("app-icon/icon-192.png", appicon_small::APPICON_192);
    add("app-icon/icon-nav.png", appicon_small::APPICON_NAV);
    add("app-icon/icon-512.png", appicon_512::APPICON_512);
    add("splash/splash-750x1334.png", splash_a::SPLASH_750);
    add("splash/splash-828x1792.png", splash_a::SPLASH_828);
    add("splash/splash-1125x2436.png", splash_a::SPLASH_1125);
    add("splash/splash-1170x2532.png", splash_b::SPLASH_1170);
    add("splash/splash-1179x2556.png", splash_b::SPLASH_1179);
    add("splash/splash-1284x2778.png", splash_c::SPLASH_1284);
    add("splash/splash-1290x2796.png", splash_c::SPLASH_1290);
    let apple = format!(
        "{}{}{}",
        apple_0::APPLE_0,
        apple_1::APPLE_1,
        apple_2::APPLE_2
    );
    m.insert("apple-touch-icon.png", decode(&apple));
    m
});

/// Byte PNG per un percorso relativo (`icons/icon-512.png`, …),
/// o `None` se il percorso non è un PNG incorporato.
pub fn png_asset(path: &str) -> Option<&'static [u8]> {
    PNGS.get(path).map(|v| v.as_slice())
}

/// Percorsi PNG incorporati.
pub fn png_paths() -> Vec<&'static str> {
    let mut paths: Vec<&'static str> = PNGS.keys().copied().collect();
    paths.sort_unstable();
    paths
}
