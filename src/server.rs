use crate::consensus::Stats;
use crate::report::{build_full_report, FullReport};
use crate::weather::{aqi_label, uv_label, weather_code_emoji, weather_code_text, wind_compass};
use axum::extract::Query;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Json};
use axum::routing::get;
use axum::Router;
use chrono::Datelike;
use rust_embed::RustEmbed;
use serde::Deserialize;

/// Località di default (Aliseo): Lissone, risolta via geocoding.
/// Coordinate verificate con Open-Meteo Geocoding: 45.61236, 9.23985.
pub const DEFAULT_CITY: &str = "Lissone";
pub const DEFAULT_LAT: f64 = 45.6124;
pub const DEFAULT_LON: f64 = 9.2399;
pub const DEFAULT_MODELS: &str = crate::openmeteo::DEFAULT_MODELS_21;
pub const VERSION: &str = "0.3.1";
pub const BUILD: &str = "20261208";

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

/// Giorni validati per l'API: 1-10, default 3. Errore leggibile se fuori intervallo.
pub fn parse_days(days: Option<u8>) -> Result<u8, String> {
    match days {
        None => Ok(3),
        Some(d) if (1..=10).contains(&d) => Ok(d),
        Some(d) => Err(format!("days deve essere tra 1 e 10 (ricevuto {d})")),
    }
}

/// Giorni per la pagina web: default 10 (come Aliseo), 1-10.
pub fn parse_days_web(days: Option<u8>) -> Result<u8, String> {
    match days {
        None => Ok(10),
        Some(d) if (1..=10).contains(&d) => Ok(d),
        Some(d) => Err(format!("days deve essere tra 1 e 10 (ricevuto {d})")),
    }
}

/// Modelli dalla query, o gli 8 di default. Mai vuoto.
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

fn urlencoding(s: &str) -> String {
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

fn med(s: &Option<Stats>) -> Option<f64> {
    s.map(|x| x.median)
}

fn fmt1(v: Option<f64>, unit: &str) -> String {
    match v {
        Some(x) => format!("{x:.1}{unit}"),
        None => "—".to_string(),
    }
}

fn fmt0(v: Option<f64>, unit: &str) -> String {
    match v {
        Some(x) => format!("{x:.0}{unit}"),
        None => "—".to_string(),
    }
}

/// "2026-12-08" -> ("Lun", "8 dic") in italiano.
fn day_label(date: &str) -> (String, String) {
    let months = [
        "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
    ];
    let weekdays = ["Lun", "Mar", "Mer", "Gio", "Ven", "Sab", "Dom"];
    if let Ok(d) = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        let wd = weekdays[d.weekday().num_days_from_monday() as usize].to_string();
        let short = format!("{} {}", d.day(), months[(d.month() - 1) as usize]);
        (wd, short)
    } else {
        ("".to_string(), date.to_string())
    }
}

/// "2026-12-08T11:00" -> "11:00".
fn hhmm(time: &str) -> String {
    time.split('T').nth(1).unwrap_or(time).chars().take(5).collect()
}

/// Etichetta di un giorno per la striscia oraria, resa ESATTAMENTE una
/// volta: "Oggi" per il primo giorno, "Domani" per il secondo,
/// "Gio 10 dic" per gli altri. (Prima il testo e lo span sotto il
/// pulsante ripetevano la data: "Gio 10 dic 10 dic".)
pub fn day_button_label(date: &str, idx: usize) -> String {
    match idx {
        0 => "Oggi".to_string(),
        1 => "Domani".to_string(),
        _ => {
            let (wd, short) = day_label(date);
            if wd.is_empty() {
                short
            } else {
                format!("{wd} {short}")
            }
        }
    }
}

/// Ora di generazione in Europe/Rome ("11:38").
///
/// `generated_at` è un RFC 3339 con offset (Europe/Rome, vedi
/// report.rs). Prima veniva tagliata la parte oraria di un timestamp
/// UTC e poi etichettata "Europe/Rome": alle 11:38 CET mostrava 10:38.
/// Qui si converte esplicitamente nel fuso Europe/Rome.
pub fn format_rome_time(rfc3339: &str) -> String {
    let parsed = chrono::DateTime::parse_from_rfc3339(rfc3339)
        .map(|dt| dt.with_timezone(&chrono_tz::Europe::Rome));
    match parsed {
        Ok(dt) => dt.format("%H:%M").to_string(),
        Err(_) => rfc3339
            .split('T')
            .nth(1)
            .map(|t| t.chars().take(5).collect())
            .unwrap_or_default(),
    }
}

/// URL di una tessera radar RainViewer v2.
///
/// Il percorso è quello restituito dall'API RainViewer
/// (`radar.past[].path`, es. "/v2/radar/1fe564832c34"), NON il
/// timestamp: con il timestamp come percorso le tessere a zoom alto
/// restituivano un segnaposto. Le tessere radar reali esistono solo
/// fino a zoom 7: da zoom 8 in su il server restituisce sempre lo
/// stesso PNG da 1370 byte con la scritta di zoom non supportato
/// (verificato live il 2026-12-08). Per questo il layer radar va
/// usato con maxZoom 7 e la mappa parte a zoom 7.
pub fn rainviewer_tile_url(path: &str, z: u8, x: u32, y: u32) -> String {
    format!("https://tilecache.rainviewer.com{path}/256/{z}/{x}/{y}/2/1_1.png")
}

/// Zoom massimo supportato dalle tessere radar RainViewer.
pub const RAINVIEWER_MAX_ZOOM: u8 = 7;

#[allow(dead_code)]
const CSS: &str = r#"
:root{--bg1:#0b3d5c;--bg2:#0a2540;--ink:#fff;--muted:#cfe3ef;--glass:rgba(10,30,50,.55);--glass2:rgba(255,255,255,.10);--line:rgba(255,255,255,.18);--teal:#2dd4bf;--yellow:#facc15;--pink:#f472b6;--green:#4ade80;--red:#f87171;--glass-alpha:.55}
[data-theme="light"]{--bg1:#7ec8e3;--bg2:#e8f4f8;--ink:#0b2536;--muted:#33566e;--glass:rgba(255,255,255,.75);--glass2:rgba(255,255,255,.6);--line:rgba(11,37,54,.15);--teal:#0d9488}
*{box-sizing:border-box}
body{margin:0;font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;color:var(--ink);background:#020617;min-height:100vh}
body::before{content:"";position:fixed;inset:0;z-index:-2;background:linear-gradient(180deg,#38bdf8 0%,#0ea5a5 26%,#0b3d5c 52%,#081c33 78%,#020617 100%)}
body::after{content:"";position:fixed;inset:0;z-index:-1;pointer-events:none;background:
radial-gradient(circle at 88% 9%,rgba(253,224,71,.95) 0 46px,rgba(253,224,71,.45) 46px 90px,rgba(253,224,71,0) 90px),
radial-gradient(ellipse at 50% 118%,#04101f 0 38%,transparent 62%)}
body.no-glass .card,body.no-glass header{background:rgba(8,28,51,.92);backdrop-filter:none}
body.large-text{font-size:1.15rem}
body.high-contrast{--muted:#fff;--line:rgba(255,255,255,.55)}
body.high-contrast .card{border-width:2px}
a{color:var(--teal)}
header{position:sticky;top:0;z-index:50;display:flex;gap:.5rem;align-items:center;flex-wrap:wrap;padding:.6rem 1rem;background:rgba(8,28,51,.75);backdrop-filter:blur(12px);border-bottom:1px solid var(--line)}
header .logo{font-size:1.4rem;font-weight:800;letter-spacing:.02em;margin-right:auto}
header .logo small{display:block;font-size:.65rem;font-weight:400;color:var(--muted);letter-spacing:.08em}
.btn{border:1px solid var(--line);background:var(--glass2);color:var(--ink);border-radius:999px;padding:.45rem .8rem;cursor:pointer;font-size:.9rem}
.btn:hover{border-color:var(--teal)}
.btn.primary{background:var(--teal);color:#04222b;border-color:transparent;font-weight:700}
main{max-width:1060px;margin:0 auto;padding:1rem}
.card{background:color-mix(in srgb,rgb(10 30 50) calc(var(--glass-alpha)*100%),transparent);border:1px solid var(--line);border-radius:22px;padding:1.1rem 1.2rem;margin:0 0 1rem;backdrop-filter:blur(14px);box-shadow:0 8px 30px rgba(0,0,0,.25)}
#toTop{position:fixed;right:1rem;bottom:1rem;z-index:60;display:none;border-radius:999px}
#toTop.show{display:block}
h1{font-size:2.6rem;margin:.1rem 0}
h2{margin:.2rem 0 .7rem;font-size:1.05rem;letter-spacing:.06em;text-transform:uppercase;color:var(--muted)}
h3{margin:.2rem 0 .6rem}
.bigtemp{font-size:4.2rem;font-weight:800;line-height:1}
.muted{color:var(--muted)}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(240px,1fr));gap:1rem}
.strip{display:flex;gap:.6rem;overflow-x:auto;padding:.2rem .1rem .6rem;scrollbar-width:thin}
.hour{min-width:86px;text-align:center;background:var(--glass2);border:1px solid var(--line);border-radius:16px;padding:.6rem .3rem;flex:0 0 auto}
.hour .t{font-size:1.25rem;font-weight:700}
.daybtn{border:1px solid var(--line);background:var(--glass2);color:var(--ink);border-radius:14px;padding:.55rem .7rem;cursor:pointer;text-align:left;min-width:96px}
.daybtn.active{border-color:var(--teal);background:rgba(45,212,191,.25)}
.bar{height:8px;border-radius:99px;background:rgba(255,255,255,.15);overflow:hidden}
.bar>i{display:block;height:100%;background:var(--teal);border-radius:99px}
.pill{display:inline-block;padding:.15rem .6rem;border-radius:99px;font-size:.8rem;font-weight:700;background:#854d0e;color:#fef08a}
.pill.green{background:#14532d;color:#bbf7d0}
.bars{display:flex;align-items:flex-end;gap:2px;height:90px}
.bars i{flex:1;background:#38bdf8;border-radius:2px 2px 0 0;min-height:2px}
table{width:100%;border-collapse:collapse}
th,td{padding:.45rem .3rem;border-bottom:1px solid var(--line);text-align:left;font-size:.95rem}
.modal{position:fixed;inset:0;background:rgba(0,0,0,.6);display:none;align-items:flex-start;justify-content:center;z-index:100;padding:4rem 1rem 1rem}
.modal.open{display:flex}
.modal .box{background:#0b2a44;color:#fff;border-radius:20px;padding:1.2rem;max-width:560px;width:100%;max-height:80vh;overflow:auto}
.modal input[type=text]{width:100%;padding:.7rem;border-radius:12px;border:1px solid var(--line);font-size:1rem;margin:.4rem 0}
.result{padding:.55rem .4rem;border-bottom:1px solid var(--line);cursor:pointer}
.result:hover{background:rgba(255,255,255,.08)}
#map{height:380px;border-radius:16px;z-index:1}
footer{color:var(--muted);font-size:.85rem;text-align:center;padding:1rem}
.hero{display:flex;flex-wrap:wrap;gap:1rem;align-items:flex-start;justify-content:space-between}
.kv{font-size:.95rem}
.kv b{font-size:1.05rem}
input,select{padding:.5rem;border-radius:10px;border:1px solid var(--line);background:var(--glass2);color:var(--ink);font-size:1rem}
"#;

#[allow(dead_code)]
const JS: &str = r#"
function getUnit(){return localStorage.getItem('atoms-unit')||'C'}
function setUnit(u){localStorage.setItem('atoms-unit',u);document.getElementById('unitBtn').textContent='°'+u;applyUnit()}
function c2f(c){return c*9/5+32}
function applyUnit(){
  var u=getUnit();
  document.querySelectorAll('[data-c]').forEach(function(el){
    var c=parseFloat(el.getAttribute('data-c'));
    if(isNaN(c))return;
    el.textContent=(u==='F'?c2f(c).toFixed(1):c.toFixed(1))+'°'+u;
  });
}
function openModal(id){document.getElementById(id).classList.add('open')}
function closeModal(id){document.getElementById(id).classList.remove('open')}
function toggleFav(){
  var el=document.getElementById('favBtn');
  var on=el.textContent.includes('♥');
  el.textContent=on?'♡ Preferiti':'♥ Preferiti';
  try{localStorage.setItem('atoms-fav-'+window.ATOMS_CITY,on?'0':'1')}catch(e){}
}
function gps(){
  if(!navigator.geolocation){alert('GPS non disponibile');return}
  navigator.geolocation.getCurrentPosition(function(p){
    location.href='/?lat='+p.coords.latitude.toFixed(4)+'&lon='+p.coords.longitude.toFixed(4);
  },function(){alert('Posizione non disponibile')});
}
function searchPlaces(q){
  var box=document.getElementById('searchResults');
  if(!q||q.length<2){box.innerHTML='';return}
  fetch('/api/search?q='+encodeURIComponent(q)).then(function(r){return r.json()}).then(function(d){
    box.innerHTML=(d.results||[]).map(function(p){
      var label=p.name+', '+(p.admin1||'')+', '+(p.country||'');
      return '<div class="result" onclick="location.href=\'/?city='+encodeURIComponent(p.name)+'\'">'+label+'</div>';
    }).join('')||'<div class="muted">Nessun risultato</div>';
  }).catch(function(){box.innerHTML='<div class="muted">Ricerca non disponibile</div>'});
}
function applyTheme(t){
  if(t==='auto'){t=window.matchMedia('(prefers-color-scheme: light)').matches?'light':'dark'}
  document.body.setAttribute('data-theme',t);
  try{localStorage.setItem('atoms-theme',t)}catch(e){}
}
function setGlass(on){
  document.body.classList.toggle('no-glass',!on);
  try{localStorage.setItem('atoms-glass',on?'1':'0')}catch(e){}
}
function setGlassIntensity(p){
  document.documentElement.style.setProperty('--glass-alpha',(p/100).toFixed(2));
  var el=document.getElementById('glassVal');if(el)el.textContent=p+'%';
  try{localStorage.setItem('atoms-glass-intensity',p)}catch(e){}
}
function setLargeText(on){document.body.classList.toggle('large-text',on);try{localStorage.setItem('atoms-large-text',on?'1':'0')}catch(e){}}
function setHighContrast(on){document.body.classList.toggle('high-contrast',on);try{localStorage.setItem('atoms-contrast',on?'1':'0')}catch(e){}}
function scrollTop(){window.scrollTo({top:0,behavior:'smooth'})}
function showDay(date){
  document.querySelectorAll('.daybtn').forEach(function(b){b.classList.toggle('active',b.getAttribute('data-day')===date)});
  document.querySelectorAll('.hour').forEach(function(h){
    if(date==='__next24__'){h.style.display=h.getAttribute('data-next24')==='1'?'':'none'}
    else{h.style.display=h.getAttribute('data-day')===date?'':'none'}
  });
}
document.addEventListener('DOMContentLoaded',function(){
  applyUnit();
  try{var th=localStorage.getItem('atoms-theme');if(th)applyTheme(th)}catch(e){}
  var mapEl=document.getElementById('map');
  if(mapEl&&window.L){
    var lat=parseFloat(mapEl.getAttribute('data-lat')),lon=parseFloat(mapEl.getAttribute('data-lon'));
    // Zoom 7: le tessere radar RainViewer sono reali solo fino a zoom 7;
    // da zoom 8 in su il server restituisce il segnaposto
    // da zoom 8 in su il server restituisce un segnaposto. Il layer radar ha quindi maxZoom 7.
    var map=L.map('map').setView([lat,lon],7);
    var osm=L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png',{attribution:'© OpenStreetMap contributors',maxZoom:19}).addTo(map);
    var sat=L.tileLayer('https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}',{attribution:'© Esri, Maxar, Earthstar Geographics',maxZoom:19});
    var radarLayer=null,radarOn=true,satOn=false;
    window.toggleRadar=function(){radarOn=!radarOn;if(radarLayer){if(radarOn)radarLayer.addTo(map);else map.removeLayer(radarLayer)}var b=document.getElementById('radarBtn');if(b)b.textContent=radarOn?'Radar: attivo':'Radar: spento'};
    window.toggleSat=function(){satOn=!satOn;if(satOn){map.removeLayer(osm);sat.addTo(map)}else{map.removeLayer(sat);osm.addTo(map)}var b=document.getElementById('satBtn');if(b)b.textContent=satOn?'Satellite: attivo':'Satellite: spento'};
    L.marker([lat,lon]).addTo(map).bindPopup(window.ATOMS_CITY||'').openPopup();
    fetch('https://api.rainviewer.com/public/weather-maps.json').then(function(r){return r.json()}).then(function(d){
      var past=d.radar&&d.radar.past;if(!past||!past.length)return;
      // path è il segmento restituito dall'API (es. "/v2/radar/1fe564832c34"),
      // NON il timestamp: con il timestamp le tessere non si caricano.
      var path=past[past.length-1].path;
      radarLayer=L.tileLayer('https://tilecache.rainviewer.com'+path+'/256/{z}/{x}/{y}/2/1_1.png',{opacity:0.6,maxZoom:7,attribution:'Radar: RainViewer'});
      if(radarOn)radarLayer.addTo(map);
    }).catch(function(){});
    map.on('click',function(e){location.href='/?lat='+e.latlng.lat.toFixed(4)+'&lon='+e.latlng.lng.toFixed(4)});
  }
  window.addEventListener('scroll',function(){
    var b=document.getElementById('toTop');if(b)b.classList.toggle('show',window.scrollY>600);
  },{passive:true});
  try{
    var gi=localStorage.getItem('atoms-glass-intensity');if(gi)setGlassIntensity(parseInt(gi,10));
    if(localStorage.getItem('atoms-glass')==='0')setGlass(false);
    if(localStorage.getItem('atoms-large-text')==='1')setLargeText(true);
    if(localStorage.getItem('atoms-contrast')==='1')setHighContrast(true);
  }catch(e){}
});
"#;

// ---------------------------------------------------------------------------
// Rendering della pagina
// ---------------------------------------------------------------------------

/// Grafico SVG temperatura 10 giorni: linee media / max / min.
#[allow(dead_code)]
fn temp_chart(days: &[crate::output::DayConsensus]) -> String {
    if days.is_empty() {
        return String::new();
    }
    let mut vals: Vec<f64> = Vec::new();
    for d in days {
        for s in [d.temperature_max, d.temperature_min] {
            if let Some(s) = s {
                vals.push(s.median);
            }
        }
    }
    if vals.is_empty() {
        return String::new();
    }
    let lo = vals.iter().cloned().fold(f64::INFINITY, f64::min) - 1.0;
    let hi = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max) + 1.0;
    let w = 900.0f64;
    let h = 220.0f64;
    let n = days.len() as f64;
    let x = |i: usize| 40.0 + (w - 80.0) * (i as f64 / (n - 1.0).max(1.0));
    let y = |v: f64| h - 30.0 - (v - lo) / (hi - lo).max(0.1) * (h - 60.0);
    let line = |get: fn(&crate::output::DayConsensus) -> Option<Stats>| -> String {
        let pts: Vec<String> = days
            .iter()
            .enumerate()
            .filter_map(|(i, d)| get(d).map(|s| format!("{:.0},{:.0}", x(i), y(s.median))))
            .collect();
        pts.join(" ")
    };
    let mean_pts: Vec<String> = days
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let m = match (d.temperature_max, d.temperature_min) {
                (Some(a), Some(b)) => Some((a.median + b.median) / 2.0),
                (Some(a), None) => Some(a.median),
                (None, Some(b)) => Some(b.median),
                _ => None,
            };
            m.map(|v| format!("{:.0},{:.0}", x(i), y(v)))
        })
        .collect();
    let labels: String = days
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let (_, short) = day_label(&d.date);
            format!(
                "<text x=\"{:.0}\" y=\"{:.0}\" fill=\"#cfe3ef\" font-size=\"11\" text-anchor=\"middle\">{}</text>",
                x(i), h - 8.0, short
            )
        })
        .collect();
    format!(
        "<svg viewBox=\"0 0 {w:.0} {h:.0}\" style=\"width:100%\" role=\"img\" aria-label=\"Andamento temperatura 10 giorni\">\
        <polyline points=\"{}\" fill=\"none\" stroke=\"#f87171\" stroke-width=\"2\"/>\
        <polyline points=\"{}\" fill=\"none\" stroke=\"#2dd4bf\" stroke-width=\"2\"/>\
        <polyline points=\"{}\" fill=\"none\" stroke=\"#38bdf8\" stroke-width=\"2\"/>{}</svg>\
        <p class=\"muted\">— Max &nbsp; — Media &nbsp; — Min</p>",
        line(|d| d.temperature_max),
        mean_pts.join(" "),
        line(|d| d.temperature_min),
        labels,
    )
}

#[allow(dead_code)]
fn render_home(report: &FullReport, q: &ConsensusQuery, days: u8) -> String {
    let city_value = q
        .city
        .clone()
        .unwrap_or_else(|| report.location.split(',').next().unwrap_or(DEFAULT_CITY).to_string());
    let today = report.days.first();
    let cur = report.current.as_ref();
    let cur_temp = cur.and_then(|c| c.temperature);
    let cur_code = cur.and_then(|c| c.weather_code).unwrap_or(2);
    let (emoji, cond) = (weather_code_emoji(cur_code), weather_code_text(cur_code));
    let feels = cur.and_then(|c| c.apparent_temperature);
    let tmax = today.and_then(|d| med(&d.temperature_max));
    let tmin = today.and_then(|d| med(&d.temperature_min));
    // Ora locale corretta: generated_at è già in Europe/Rome, e
    // format_rome_time la converte esplicitamente in quel fuso.
    let updated = format_rome_time(&report.generated_at);
    // Fonti attive: solo i modelli che hanno restituito almeno un valore.
    // Niente 3B Meteo / Aeronautica / ARPAE: ATOMS non li scarica.
    let active = if report.models_active.is_empty() {
        report.models.clone()
    } else {
        report.models_active.clone()
    };
    let models_display: Vec<&str> = active
        .iter()
        .map(|m| crate::openmeteo::model_display_name(m))
        .collect();
    let models_short = if models_display.len() > 8 {
        format!("{}, …", models_display[..8].join(", "))
    } else {
        models_display.join(", ")
    };
    let models_list = models_display.join(", ");
    let models_count = active.len();

    // --- Allerte ---
    let alerts_html = if report.alerts.is_empty() {
        "<p class=\"muted\">Nessuna allerta attiva.</p>".to_string()
    } else {
        report
            .alerts
            .iter()
            .map(|a| {
                format!(
                    "<div style=\"border-left:4px solid var(--yellow);padding:.4rem .7rem;margin:.4rem 0\"><span class=\"pill\">{}</span> <b>{}</b> · {}<br><span class=\"muted\">{}</span></div>",
                    html_escape(&a.level),
                    html_escape(&a.title),
                    html_escape(&a.time),
                    html_escape(&a.description),
                )
            })
            .collect::<String>()
    };

    // --- Oraria: prime 24h + selettore giorni ---
    let mut hour_days: Vec<String> = Vec::new();
    for h in &report.hourly {
        let d = h.time.split('T').next().unwrap_or("").to_string();
        if !hour_days.contains(&d) {
            hour_days.push(d);
        }
    }
    let day_buttons: String = std::iter::once(
        "<button class=\"daybtn active\" data-day=\"__next24__\" onclick=\"showDay('__next24__')\">Prossime 24h</button>".to_string(),
    )
    .chain(hour_days.iter().enumerate().map(|(i, d)| {
            let label = day_button_label(d, i);
            format!(
                "<button class=\"daybtn\" data-day=\"{d}\" onclick=\"showDay('{d}')\">{label}</button>"
            )
        }))
        .collect();
    // Ora corrente (ISO) per partire dalle "prossime 24h" invece che da mezzanotte.
    let now_iso = cur
        .map(|c| c.time.clone())
        .unwrap_or_default();
    let now_idx = report
        .hourly
        .iter()
        .position(|h| h.time >= now_iso)
        .unwrap_or(0);
    let hours_html: String = report
        .hourly
        .iter()
        .enumerate()
        .map(|(i, h)| {
            let day = h.time.split('T').next().unwrap_or("");
            let code = h.weather_code.unwrap_or(2);
            let rel = h
                .temperature
                .map(|s| format!("Affidabilità {:.0}%", s.agreement * 100.0))
                .unwrap_or_default();
            let next24 = i >= now_idx && i < now_idx + 24;
            let hidden = if next24 { "" } else { " style=\"display:none\"" };
            format!(
                "<div class=\"hour\" data-day=\"{day}\" data-next24=\"{}\"{hidden}><div>{}</div><div style=\"font-size:1.4rem\">{}</div><div class=\"t\"><span data-c=\"{:.1}\">{:.1}°C</span></div><div class=\"muted\" style=\"font-size:.8rem\">💧 {}</div><div class=\"muted\" style=\"font-size:.75rem\">{rel}</div></div>",
                if next24 { "1" } else { "0" },
                hhmm(&h.time),
                weather_code_emoji(code),
                h.temperature.map(|s| s.median).unwrap_or(0.0),
                h.temperature.map(|s| s.median).unwrap_or(0.0),
                h.precipitation_probability
                    .map(|s| format!("{:.0}%", s.median))
                    .unwrap_or_else(|| "—".into()),
            )
        })
        .collect();

    // --- Nowcast 15 minuti: prossime 12 ore ---
    let nowcast: String = {
        let now15 = report
            .minutely
            .iter()
            .position(|p| p.time >= now_iso)
            .unwrap_or(0);
        let pts: Vec<_> = report.minutely.iter().skip(now15).take(48).collect();
        let all_zero = pts
            .iter()
            .all(|p| p.precipitation.map(|s| s.median).unwrap_or(0.0) <= 0.0);
        let max_p = pts
            .iter()
            .filter_map(|p| p.precipitation.map(|s| s.median))
            .fold(0.0f64, f64::max)
            .max(0.1);
        let bars: String = pts
            .iter()
            .map(|p| {
                let v = p.precipitation.map(|s| s.median).unwrap_or(0.0);
                let h = (v / max_p * 88.0 + 2.0).min(90.0);
                format!("<i style=\"height:{h:.0}px\" title=\"{}: {:.2} mm\"></i>", hhmm(&p.time), v)
            })
            .collect();
        let msg = if all_zero {
            "Niente pioggia, grandine o neve per le prossime 12 ore. Tutte le fonti concordano: resta asciutto."
        } else {
            "Precipitazioni previste nelle prossime 12 ore (barre ogni 15 minuti)."
        };
        format!("<p>{msg}</p><div class=\"bars\">{bars}</div><p class=\"muted\" style=\"font-size:.8rem\">Legenda: blu pioggia · fucsia grandine · azzurro neve · ambra temporale (valori in mm per 15 minuti)</p>")
    };

    // --- 10 giorni: tabella + grafico + statistiche ---
    let mut all_max: Vec<f64> = Vec::new();
    let mut all_min: Vec<f64> = Vec::new();
    let mut all_mean: Vec<f64> = Vec::new();
    for d in &report.days {
        if let Some(s) = d.temperature_max {
            all_max.push(s.median);
        }
        if let Some(s) = d.temperature_min {
            all_min.push(s.median);
        }
        if let (Some(a), Some(b)) = (d.temperature_max, d.temperature_min) {
            all_mean.push((a.median + b.median) / 2.0);
        }
    }
    let mean_temp = if all_mean.is_empty() {
        None
    } else {
        Some(all_mean.iter().sum::<f64>() / all_mean.len() as f64)
    };
    let max_temp = all_max.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let min_temp = all_min.iter().cloned().fold(f64::INFINITY, f64::min);
    let stats_line = match (mean_temp, max_temp.is_finite(), min_temp.is_finite()) {
        (Some(m), true, true) => format!(
            "Media: {:.1}°C · Massima: {:.1}°C · Minima: {:.1}°C · Escursione: {:.1}°C",
            m,
            max_temp,
            min_temp,
            max_temp - min_temp
        ),
        _ => "Statistiche non disponibili".to_string(),
    };
    let day_rows: String = report
        .days
        .iter()
        .map(|d| {
            let (wd, short) = day_label(&d.date);
            // Icona del giorno: codice delle 12:00
            let code = report
                .hourly
                .iter()
                .find(|h| h.time.starts_with(&d.date) && h.time.contains("T12:"))
                .and_then(|h| h.weather_code)
                .unwrap_or(2);
            format!(
                "<tr><td><b>{wd} {short}</b></td><td style=\"font-size:1.2rem\">{}</td><td><span data-c=\"{:.1}\">{:.1}°C</span></td><td><span data-c=\"{:.1}\">{:.1}°C</span></td><td>{}</td><td>{}</td></tr>",
                weather_code_emoji(code),
                d.temperature_max.map(|s| s.median).unwrap_or(0.0),
                d.temperature_max.map(|s| s.median).unwrap_or(0.0),
                d.temperature_min.map(|s| s.median).unwrap_or(0.0),
                d.temperature_min.map(|s| s.median).unwrap_or(0.0),
                d.precipitation_sum
                    .map(|s| format!("{:.1} mm", s.median))
                    .unwrap_or_else(|| "—".into()),
                d.precipitation_probability_max
                    .map(|s| format!("{:.0}%", s.median))
                    .unwrap_or_else(|| "—".into()),
            )
        })
        .collect();

    // --- Schede ambientali (giorno corrente) ---
    let uv = today.and_then(|d| med(&d.uv_index_max));
    let (uv_lab, uv_adv) = uv.map(uv_label).unwrap_or(("—", "Dati UV non disponibili."));
    // Intervallo onesto tra i modelli che restituiscono l'UV (pochi in
    // dicembre): mediana 1.6, non forzata a 4 come in Aliseo.
    let uv_range = match today.and_then(|d| d.uv_index_max) {
        Some(s) => format!(
            "Intervallo modelli: {:.1}–{:.1} ({} modelli)",
            s.min, s.max, s.count
        ),
        None => "UV non restituito dai modelli per oggi.".to_string(),
    };
    let pressure_msl = fmt1(cur.and_then(|c| c.pressure_msl), " hPa");
    let wind_dir = cur.and_then(|c| c.wind_direction);
    let wind_txt = match wind_dir {
        Some(d) => format!("{} ({:.0}°)", wind_compass(d), d),
        None => "—".to_string(),
    };
    let sunrise = today.and_then(|d| d.sunrise.clone()).unwrap_or_else(|| "—".into());
    let sunset = today.and_then(|d| d.sunset.clone()).unwrap_or_else(|| "—".into());
    let humidity = cur.and_then(|c| c.relative_humidity);
    // Punto di rugiada all'ora corrente (prima ora disponibile)
    let dew = report
        .hourly
        .first()
        .and_then(|h| med(&h.dew_point));
    let pressure = cur.and_then(|c| c.surface_pressure);
    let aqi_html = match &report.air_quality {
        Some(a) => {
            let aqi = a.european_aqi.unwrap_or(0.0);
            let (lab, adv) = aqi_label(aqi);
            format!(
                "<div class=\"kv\">Indice europeo: <b>{:.0} · {lab}</b></div><div class=\"kv\">PM2.5: <b>{}</b> · PM10: <b>{}</b></div><p class=\"muted\">{adv}</p>",
                aqi,
                a.pm2_5.map(|v| format!("{v:.0} µg/m³")).unwrap_or_else(|| "—".into()),
                a.pm10.map(|v| format!("{v:.0} µg/m³")).unwrap_or_else(|| "—".into()),
            )
        }
        None => "<p class=\"muted\">Qualità dell'aria non disponibile.</p>".to_string(),
    };

    let api_link = format!(
        "/api/consensus?city={}&days={}",
        urlencoding(&city_value),
        days
    );
    let conf = &report.confidence;

    format!(
        r#"<!DOCTYPE html>
<html lang="it"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>ATOMS — meteo consensus</title>
<link rel="stylesheet" href="https://unpkg.com/leaflet@1.9.4/dist/leaflet.css">
<style>{css}</style>
</head><body>
<header><div class="logo">☁️ ATOMS<small>METEO CONSENSUS · v{ver}</small></div>
<button class="btn" id="unitBtn" onclick="setUnit(getUnit()==='C'?'F':'C')">°C</button>
<button class="btn" onclick="openModal('searchModal')">🔍 Cerca località</button>
<button class="btn" onclick="gps()">📍 Posizione GPS</button>
<button class="btn" onclick="openModal('howModal')">Come Funziona</button>
<button class="btn" onclick="openModal('a11yModal')">Accessibilità</button>
<button class="btn" onclick="document.getElementById('alerts').scrollIntoView()">🔔 Allerte ({n_alerts})</button>
<button class="btn" onclick="openModal('settingsModal')">⚙️ Impostazioni</button>
</header>
<main>
<section class="card hero">
<div>
<div class="muted">{loc} · Aggiornato: {updated} · {tz}</div>
<div style="font-size:3rem">{emoji}</div>
<div class="bigtemp"><span data-c="{cur_t:.1}">{cur_t:.1}°C</span></div>
<div style="font-size:1.2rem">{cond}</div>
<div class="muted">Percepita <span data-c="{feels:.1}">{feels:.1}°C</span> · Max <span data-c="{tmax:.1}">{tmax:.1}°C</span> · Min <span data-c="{tmin:.1}">{tmin:.1}°C</span></div>
<div style="margin-top:.6rem">Consenso <b>{n_models} Fonti</b> ({models_short})</div>
<div class="bar" style="margin-top:.4rem"><i style="width:{agree:.0}%"></i></div>
<div class="muted" style="font-size:.85rem">Accordo medio: {agree:.0}%</div>
</div>
<div>
<button class="btn" id="favBtn" onclick="toggleFav()">♡ Preferiti</button>
<button class="btn primary" onclick="location.reload()">↻ Aggiorna previsioni</button>
</div>
</section>

<section class="card" id="alerts"><h2>⚠️ Allerte meteo</h2>{alerts}</section>

<section class="card"><h2>Forecast Confidence</h2>
<div class="kv">Punteggio: <b>{score}/100 · {label}</b></div>
<div class="bar"><i style="width:{score}%"></i></div>
<p class="muted">Accordo modelli: {agree:.0}% · Dispersione media ±{disp:.1}°C · Rischio meteo: {risk} · Modelli globali Open-Meteo, senza pesi locali inventati.</p>
</section>

<section class="card"><h2>Previsione oraria</h2>
<div style="display:flex;gap:.4rem;flex-wrap:wrap;margin-bottom:.6rem">{day_buttons}</div>
<div class="strip">{hours}</div>
</section>

<section class="card"><h2>Nowcast precipitazioni — precisione al quarto d'ora</h2>{nowcast}</section>

<section class="card"><h2>Previsioni a {days} giorni — dettaglio</h2>
<p class="muted">{stats}</p>
{chart}
<table><tr><th>Giorno</th><th></th><th>Max</th><th>Min</th><th>Precip.</th><th>Prob.</th></tr>{day_rows}</table>
</section>

<section class="grid">
<div class="card"><h2>☀️ Indice UV massimo</h2><div class="kv"><b>{uv_lab}</b> · {uv}</div><div class="kv muted">{uv_range}</div><p class="muted">{uv_adv}</p></div>
<div class="card"><h2>💨 Vento &amp; raffiche</h2><div class="kv">Direzione: <b>{wind_txt}</b></div><div class="kv">Velocità: <b>{wind}</b> · Raffiche: <b>{gusts}</b></div></div>
<div class="card"><h2>🌅 Luce solare &amp; orari</h2><div class="kv">Alba: <b>{sunrise}</b> · Tramonto: <b>{sunset}</b></div></div>
<div class="card"><h2>💧 Umidità relativa</h2><div class="kv">Umidità: <b>{hum}</b> · Punto di rugiada: <b>{dew}</b></div></div>
<div class="card"><h2>📊 Pressione barica</h2><div class="kv"><b>{pressure}</b></div><div class="kv">Livello del mare: <b>{pressure_msl}</b></div><p class="muted">Pressione di superficie e a livello del mare (modello Open-Meteo, ora corrente).</p></div>
<div class="card"><h2>🌫️ Qualità dell'aria (AQI)</h2>{aqi}</div>
</section>

<section class="card"><h2>🗺️ Mappa: radar pioggia, temperatura e pioggia. Tocca un punto per le previsioni</h2>
<div style="display:flex;gap:.4rem;flex-wrap:wrap;margin-bottom:.6rem"><button class="btn" id="radarBtn" onclick="toggleRadar()">Radar: attivo</button><button class="btn" id="satBtn" onclick="toggleSat()">Satellite: spento</button></div>
<div id="map" data-lat="{lat:.4}" data-lon="{lon:.4}"></div>
<p class="muted">Radar: RainViewer (fino a zoom 7) · Mappe: © OpenStreetMap contributors · Tocca un punto qualsiasi, anche in mare, per le previsioni di quel punto.</p></section>

<p><a href="{api}">Vedi come JSON</a> · <a href="/health">health</a> · <a href="/api/consensus?city={city_enc}&amp;days={days}">API</a></p>
</main>
<footer>
<p><b>ATOMS</b> · Previsioni Meteo Multi-Modello · Version {ver} · BETA · build{build} · BY THEGENIUS08</p>
<p>Modelli (solo quelli effettivamente usati): {models}</p>
<p>Dati meteo: Open-Meteo.com · Radar: RainViewer · Mappe: OpenStreetMap · Geocoding: Open-Meteo</p>
<p><a style="cursor:pointer" onclick="openModal('howModal')">Privacy e dati</a> · Il consenso è la mediana dei modelli elencati sopra; nessuna fonte inventata.</p>
</footer>
<button class="btn primary" id="toTop" onclick="scrollTop()">↑ Torna in alto</button>

<div class="modal" id="searchModal"><div class="box">
<h3>🔍 Cerca località</h3>
<input type="text" placeholder="Scrivi una città…" oninput="searchPlaces(this.value)">
<div id="searchResults"></div>
<h3 style="margin-top:1rem">Le tue zone</h3>
<div class="result" onclick="location.href='/?city=Lissone'">Lissone, Lombardia, Italia</div>
<div class="result" onclick="location.href='/?city=Milano'">Milano, Lombardia, Italia</div>
<div class="result" onclick="location.href='/?city=Lecco'">Lecco, Lombardia, Italia</div>
<div class="result" onclick="location.href='/?city=Como'">Como, Lombardia, Italia</div>
<div class="result" onclick="location.href='/?city=Torino'">Torino, Piemonte, Italia</div>
<div class="result" onclick="location.href='/?city=Roma'">Roma, Lazio, Italia</div>
<button class="btn" onclick="gps()">📍 Usa posizione GPS</button>
<button class="btn" onclick="closeModal('searchModal')">Chiudi</button>
</div></div>

<div class="modal" id="howModal"><div class="box">
<h3>Come funziona ATOMS</h3>
<p>ATOMS scarica le previsioni da <b>{n_models} modelli globali Open-Meteo</b> e ne calcola il consenso con la <b>mediana</b>: il valore centrale, robusto rispetto a un modello fuori scala. Per ogni variabile mostra anche media, minimo, massimo, spread e accordo tra modelli.</p>
<p>Più modelli concordano, più la previsione è stabile. L'intervallo di confidenza al 90% deriva direttamente dallo spread tra i modelli. La previsione si aggiorna a ogni caricamento della pagina.</p>
<p>Modelli: {models}.</p>
<p class="muted">Nessun peso inventato per centro: tutti i modelli contano allo stesso modo, e i valori nulli di un modello per una variabile vengono semplicemente saltati.</p>
<button class="btn" onclick="closeModal('howModal')">Chiudi</button>
</div></div>

<div class="modal" id="settingsModal"><div class="box">
<h3>⚙️ Impostazioni</h3>
<p>Aspetto: <button class="btn" onclick="applyTheme('light')">Chiaro</button> <button class="btn" onclick="applyTheme('dark')">Scuro</button> <button class="btn" onclick="applyTheme('auto')">Auto</button></p>
<p>Liquid Glass: <button class="btn" onclick="setGlass(true)">Attivo</button> <button class="btn" onclick="setGlass(false)">Spento</button></p>
<p>Intensità vetro: <input type="range" min="20" max="90" value="55" oninput="setGlassIntensity(this.value)"> <span id="glassVal">55%</span></p>
<p>Unità: <button class="btn" onclick="setUnit('C')">°C</button> <button class="btn" onclick="setUnit('F')">°F</button></p>
<p class="muted">Le preferenze sono salvate in questo browser.</p>
<button class="btn" onclick="closeModal('settingsModal')">Chiudi</button>
</div></div>

<div class="modal" id="a11yModal"><div class="box">
<h3>Accessibilità</h3>
<p>Testo grande: <button class="btn" onclick="setLargeText(true)">Attivo</button> <button class="btn" onclick="setLargeText(false)">Spento</button></p>
<p>Alto contrasto: <button class="btn" onclick="setHighContrast(true)">Attivo</button> <button class="btn" onclick="setHighContrast(false)">Spento</button></p>
<p>Riduzione movimento: il sito non usa animazioni pesanti; le transizioni sono minime.</p>
<p class="muted">Le preferenze sono salvate in questo browser.</p>
<button class="btn" onclick="closeModal('a11yModal')">Chiudi</button>
</div></div>

<script src="https://unpkg.com/leaflet@1.9.4/dist/leaflet.js"></script>
<script>window.ATOMS_CITY="{city_js}";{js}</script>
</body></html>"#,
        css = CSS,
        ver = VERSION,
        n_alerts = report.alerts.len(),
        loc = html_escape(&report.location),
        updated = updated,
        tz = html_escape(&report.timezone),
        emoji = emoji,
        cur_t = cur_temp.unwrap_or(0.0),
        cond = cond,
        feels = feels.unwrap_or(cur_temp.unwrap_or(0.0)),
        tmax = tmax.unwrap_or(0.0),
        tmin = tmin.unwrap_or(0.0),
        n_models = models_count,
        models_short = html_escape(&models_short),
        models = html_escape(&models_list),
        agree = conf.agreement * 100.0,
        alerts = alerts_html,
        score = conf.score,
        label = html_escape(&conf.label),
        disp = conf.dispersion,
        risk = html_escape(&conf.risk),
        day_buttons = day_buttons,
        hours = hours_html,
        nowcast = nowcast,
        days = days,
        stats = stats_line,
        chart = temp_chart(&report.days),
        day_rows = day_rows,
        uv_lab = uv_lab,
        uv = fmt1(uv, ""),
        uv_range = html_escape(&uv_range),
        uv_adv = uv_adv,
        wind_txt = wind_txt,
        wind = fmt1(cur.and_then(|c| c.wind_speed), " km/h"),
        gusts = fmt1(cur.and_then(|c| c.wind_gusts), " km/h"),
        sunrise = sunrise,
        sunset = sunset,
        hum = fmt0(humidity, "%"),
        dew = fmt1(dew, " °C"),
        pressure = fmt1(pressure, " hPa"),
        pressure_msl = pressure_msl,
        aqi = aqi_html,
        build = BUILD,
        lat = report.latitude,
        lon = report.longitude,
        api = api_link,
        city_enc = urlencoding(&city_value),
        city_js = city_value.replace('\\', "\\\\").replace('"', "\\\"").replace('\'', "\\'"),
        js = JS,
    )
}

// ---------------------------------------------------------------------------
// Rotte
// ---------------------------------------------------------------------------

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

fn resolve_query_location(q: &ConsensusQuery) -> (Option<&str>, Option<f64>, Option<f64>) {
    match (&q.city, q.lat, q.lon) {
        (Some(c), _, _) => (Some(c.as_str()), None, None),
        (None, Some(lat), Some(lon)) => (None, Some(lat), Some(lon)),
        _ => (Some(DEFAULT_CITY), None, None),
    }
}

/// Frontend Aliseo incorporato NEL binario in fase di compilazione
/// (`web/`, solo file di testo: `index.html`, `manifest.json`,
/// `sw.js`, `assets/*.js/*.css`).
///
/// Perché: su Vercel il runtime Rust non include la directory `web/`
/// nel bundle serverless e la working directory non è quella del
/// progetto, quindi servire i file da disco (`ServeDir` su `web/`)
/// falliva a runtime e `/` rispondeva "Frontend non trovato."
/// (pagina bianca, commit b0e462e, 2026-12-08). Con `rust-embed` i
/// file sono dentro il binario: nessuna dipendenza da filesystem,
/// working directory o variabili d'ambiente a runtime. Se `web/`
/// mancasse in fase di build, la compilazione fallisce: non può più
/// succedere che il server parta senza frontend.
///
/// I PNG (icone/splash) sono esclusi da rust-embed perché il
/// connettore GitHub rifiuta i contenuti binari: non sono mai stati
/// caricati nel repository e non esisterebbero nella build Vercel.
/// Sono invece incorporati come stringhe base64 in
/// `src/png_assets.rs` (modulo `png_data/`), quindi sono testo
/// caricabile con un push normale e arrivano comunque nel binario;
/// `spa_fallback` li serve prima del fallback SPA, così
/// `/icons/icon-512.png` ecc. restituiscono il PNG vero e non
/// `index.html` (0.3.1 li serviva sbagliati).
#[derive(RustEmbed)]
#[folder = "web/"]
#[exclude = "*.png"]
struct Frontend;

/// Contenuto di un file del frontend incorporato, o `None` se il
/// percorso non è tra quelli incorporati (es. i PNG esclusi).
pub fn embedded_asset(path: &str) -> Option<Vec<u8>> {
    Frontend::get(path).map(|f| f.data.into_owned())
}

/// Nomi di tutti i file incorporati (per test e diagnostica).
pub fn embedded_files() -> Vec<String> {
    Frontend::iter().map(|p| p.to_string()).collect()
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        _ => "application/octet-stream",
    }
}

fn serve_bytes(path: &str, bytes: Vec<u8>) -> axum::response::Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, content_type(path))],
        bytes,
    )
        .into_response()
}

/// `GET /`: il frontend originale Aliseo (`web/index.html`, byte
/// identico all'originale a parte un commento HTML), incorporato nel
/// binario. Il frontend è una SPA React che scarica i dati
/// direttamente da Open-Meteo nel browser; il server Rust qui serve
/// solo i file statici.
async fn serve_index() -> impl IntoResponse {
    match embedded_asset("index.html") {
        Some(bytes) => serve_bytes("index.html", bytes),
        // Impossibile in pratica: se web/index.html manca, la build
        // fallisce. Resta un 500 esplicito, mai una pagina bianca.
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Errore interno: frontend non incorporato nel binario.",
        )
            .into_response(),
    }
}

/// Fallback SPA: un percorso non-API che corrisponde a un file
/// incorporato (`/assets/*`, `/manifest.json`, `/sw.js`, …) serve
/// quel file; gli altri percorsi (non `/api/*`) servono `index.html`,
/// come fa Aliseo. Le rotte `/api/*` sconosciute danno 404 JSON.
async fn spa_fallback(uri: Uri) -> impl IntoResponse {
    let path = uri.path();
    if path.starts_with("/api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "rotta API sconosciuta" })),
        )
            .into_response();
    }
    let rel = path.trim_start_matches('/');
    if !rel.is_empty() && !rel.contains("..") {
        // Prima i PNG incorporati come base64 (src/png_assets.rs):
        // senza questo controllo cadrebbero nel fallback SPA e
        // riceverebbero index.html invece del PNG vero.
        if let Some(bytes) = crate::png_assets::png_asset(rel) {
            return serve_bytes(rel, bytes.to_vec());
        }
        if let Some(bytes) = embedded_asset(rel) {
            return serve_bytes(rel, bytes);
        }
    }
    serve_index().await.into_response()
}

async fn api_consensus(Query(q): Query<ConsensusQuery>) -> impl IntoResponse {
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
    let (city, lat, lon) = resolve_query_location(&q);
    match build_full_report(city, lat, lon, days, &models).await {
        Ok(report) => (StatusCode::OK, Json(report)).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

async fn api_search(Query(q): Query<SearchQuery>) -> impl IntoResponse {
    let query = q.q.unwrap_or_default();
    if query.trim().len() < 2 {
        return Json(serde_json::json!({ "results": [] }));
    }
    match crate::geocode::search_places(&query, 8).await {
        Ok(places) => Json(serde_json::json!({ "results": places })),
        Err(e) => Json(serde_json::json!({ "results": [], "error": e.to_string() })),
    }
}

async fn api_nowcast(Query(q): Query<ConsensusQuery>) -> impl IntoResponse {
    let models = parse_models(q.models.as_deref());
    let (city, lat, lon) = resolve_query_location(&q);
    match build_full_report(city, lat, lon, 2, &models).await {
        Ok(report) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "location": report.location,
                "minutely": report.minutely.iter().take(96).collect::<Vec<_>>(),
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub fn app() -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/health", get(health))
        .route("/api/consensus", get(api_consensus))
        .route("/api/search", get(api_search))
        .route("/api/nowcast", get(api_nowcast))
        // File statici del frontend Aliseo (incorporati nel binario)
        // e fallback SPA: gestiti da spa_fallback, che serve il file
        // incorporato se esiste, altrimenti index.html.
        .fallback(spa_fallback)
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
        assert_eq!(parse_days(Some(10)).unwrap(), 10);
        assert!(parse_days(Some(0)).is_err());
        assert!(parse_days(Some(11)).is_err());
    }

    #[test]
    fn parse_days_web_default_is_10() {
        assert_eq!(parse_days_web(None).unwrap(), 10);
        assert_eq!(parse_days_web(Some(7)).unwrap(), 7);
        assert!(parse_days_web(Some(11)).is_err());
    }

    #[test]
    fn parse_models_default_is_21() {
        assert_eq!(parse_models(None).len(), 21);
        assert_eq!(
            parse_models(Some("ecmwf_ifs025, gfs_seamless,ecmwf_ifs025")),
            vec!["ecmwf_ifs025".to_string(), "gfs_seamless".to_string()]
        );
        assert_eq!(parse_models(Some(",,,")).len(), 21);
        // Tutti distinti e tutti nomi reali Open-Meteo.
        let all = parse_models(None);
        let mut sorted = all.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 21);
        assert!(all.contains(&"ecmwf_ifs025".to_string()));
        assert!(all.contains(&"bom_access_global".to_string()));
    }

    #[test]
    fn day_button_label_rendered_once() {
        // Bug: "Gio 10 dic 10 dic". L'etichetta deve comparire una sola volta.
        let label = day_button_label("2026-12-10", 2);
        assert_eq!(label, "Gio 10 dic");
        assert_eq!(label.matches("10 dic").count(), 1);
        assert_eq!(day_button_label("2026-12-08", 0), "Oggi");
        assert_eq!(day_button_label("2026-12-09", 1), "Domani");
    }

    #[test]
    fn format_rome_time_converts_utc_to_cet() {
        // Bug: "Aggiornato: 10:38 · Europe/Rome" alle 11:38 CET.
        // 10:38 UTC = 11:38 in Europe/Rome (CET, +1) l'8 dicembre.
        assert_eq!(format_rome_time("2026-12-08T10:38:00Z"), "11:38");
        assert_eq!(format_rome_time("2026-12-08T11:38:00+01:00"), "11:38");
        assert_eq!(format_rome_time("2026-07-08T10:38:00Z"), "12:38"); // CEST, +2
    }

    #[test]
    fn rainviewer_tile_url_uses_api_path_not_time() {
        // Bug: le tessere radar usavano il timestamp come percorso e
        // mostravano un segnaposto di zoom non supportato. Il percorso è quello
        // restituito dall'API (radar.past[].path).
        let url = rainviewer_tile_url("/v2/radar/1fe564832c34", 7, 67, 45);
        assert_eq!(
            url,
            "https://tilecache.rainviewer.com/v2/radar/1fe564832c34/256/7/67/45/2/1_1.png"
        );
        assert!(!url.contains("1796726400"));
        assert_eq!(RAINVIEWER_MAX_ZOOM, 7);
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
    fn default_city_is_lissone() {
        assert_eq!(DEFAULT_CITY, "Lissone");
        assert!((DEFAULT_LAT - 45.6124).abs() < 1e-3);
        assert!((DEFAULT_LON - 9.2399).abs() < 1e-3);
    }

    #[test]
    fn day_label_italian() {
        // 2026-12-08 è un martedì.
        let (wd, short) = day_label("2026-12-08");
        assert_eq!(wd, "Mar");
        assert_eq!(short, "8 dic");
        assert_eq!(hhmm("2026-12-08T11:30"), "11:30");
    }

    #[test]
    fn temp_chart_renders_svg() {
        let days = vec![crate::output::DayConsensus {
            date: "2026-12-08".to_string(),
            temperature_max: crate::consensus::consensus(&[5.0, 6.0], 10.0),
            temperature_min: crate::consensus::consensus(&[-2.0, -3.0], 10.0),
            ..Default::default()
        }];
        let svg = temp_chart(&days);
        assert!(svg.contains("<svg"));
        assert!(svg.contains("polyline"));
        assert!(temp_chart(&[]).is_empty());
    }
}
