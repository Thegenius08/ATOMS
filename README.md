# ATOMS — meteo consensus

**ATOMS** è un'app meteo multi-modello in Rust, ispirata ad Aliseo: confronta
le previsioni di più modelli meteorologici e ne calcola un **consenso**: per
ogni giorno (e, se richiesto, per ogni ora) aggrega i valori di tutti i
modelli con mediana, media, minimo, massimo, spread e un indice di accordo.

Funziona come CLI e come server web. Dalla 0.3.0 il server Rust
**serve il frontend originale di Aliseo** (la SPA di Matteo/Fvma,
byte-identica) e in più espone le API Rust `/api/*` e la CLI:
ATOMS è quindi in parte Rust (backend + API + CLI) e in parte il
frontend originale Aliseo. Dalla 0.3.1 il frontend è **incorporato
nel binario Rust** in fase di compilazione (vedi sotto): non dipende
più da nessun file a runtime.

Dati: [Open-Meteo](https://open-meteo.com/) — Forecast API, Geocoding API
e Air Quality API. **Non serve nessuna chiave API.**
Radar: RainViewer. Mappe: OpenStreetMap.

## Modelli

Di default vengono usati **21 modelli reali Open-Meteo** (come Aliseo,
che ne dichiara 21; tutti verificati live contro l'API). Solo i modelli
che restituiscono dati contano come fonti attive; i valori nulli
vengono saltati, quindi il conteggio varia per variabile/giorno:

- `ecmwf_ifs025` — ECMWF IFS (0.25°)
- `ecmwf_aifs025` — ECMWF AIFS (0.25°)
- `ecmwf_ifs` — ECMWF IFS
- `gfs_seamless` — GFS Seamless (NOAA)
- `ncep_gfs_global` — GFS Global (NOAA)
- `icon_seamless` — ICON Seamless (DWD)
- `dwd_icon_global` — ICON Global (DWD)
- `dwd_icon_eu` — ICON EU (DWD)
- `meteofrance_seamless` — Météo-France Seamless
- `meteofrance_arpege_europe` — ARPEGE Europa
- `gem_seamless` — GEM Seamless (Canada)
- `cmc_gem_gdps` — GEM GDPS (Canada)
- `ukmo_seamless` — UK Met Office
- `jma_seamless` — JMA Seamless (Giappone)
- `jma_gsm` — JMA GSM (Giappone)
- `kma_seamless` — KMA Seamless (Corea)
- `metno_seamless` — MET Norway
- `knmi_seamless` — KNMI Harmonie (Paesi Bassi)
- `dmi_seamless` — DMI Harmonie (Danimarca)
- `cma_grapes_global` — CMA GRAPES (Cina)
- `bom_access_global` — BOM ACCESS (Australia)

Se la chiamata a 21 modelli fallisce, ATOMS riprova con 8 e poi con i
4 originali (ECMWF, GFS, ICON, Météo-France). Puoi cambiarli con
`--models`, ad esempio `--models ecmwf_ifs025,gfs_seamless`.

**Onestà sui dati:** ATOMS dichiara solo i modelli che usa davvero.
Non dichiara 50 fonti né 3B Meteo / Aeronautica / ARPAE: quelli non
li scarica. Aliseo ne dichiara 50 (33 attive); ATOMS ne usa 21, tutti
Open-Meteo, e lo scrive nel piè di pagina e nella barra del consenso
("Consenso N Fonti" = modelli che hanno restituito almeno un valore).

## Installazione

```bash
cargo install --path .
# oppure, per compilare in locale:
cargo build --release
# il binario è in ./target/release/atoms
```

Requisiti: Rust 1.70+ (testato con Rust 1.100.1).

## Uso

```bash
# Milano, 3 giorni (default)
atoms --lat 45.4642 --lon 9.19

# Milano, 2 giorni
atoms --lat 45.4642 --lon 9.19 --days 2

# Roma, risolta via geocoding
atoms --city Roma

# Roma, 5 giorni, solo 2 modelli, anche il dettaglio orario
atoms --city Roma --days 5 --models ecmwf_ifs025,gfs_seamless --hourly

# Output in JSON
atoms --lat 45.4642 --lon 9.19 --days 2 --json

# Aiuto
atoms --help
```

Opzioni:

| Opzione | Default | Descrizione |
|---|---|---|
| `--lat` / `--lon` | — | Coordinate (serve coppia, in alternativa a `--city`) |
| `--city <nome>` | — | Città, risolta con Open-Meteo Geocoding |
| `--days <1-7>` | `3` | Giorni di previsione |
| `--models <lista>` | 21 modelli sopra | Modelli separati da virgola |
| `--json` | — | Output JSON invece che tabella leggibile |
| `--hourly` | — | Aggiunge il consenso orario (temperatura, probabilità precipitazioni, vento) |

## Web / Vercel

ATOMS può funzionare anche come server web, oltre che come CLI.
La CLI resta invariata: se dai una posizione (`--city` o `--lat/--lon`)
funziona come prima.

```bash
# Server locale sulla porta 3000
atoms serve
# oppure, con porta esplicita
atoms serve --port 3001
# equivalente con flag
atoms --serve --port 3001
```

Se la variabile `PORT` è impostata e non dai nessuna posizione, il
server parte da solo (è il caso Vercel, che avvia il binario senza
argomenti ma con `PORT` impostata). Prima, senza argomenti, la CLI
usciva con errore e Vercel rispondeva 500 `FUNCTION_INVOCATION_FAILED`.

### Pagina web (il frontend originale Aliseo)

`GET /` serve `web/index.html`: **il frontend originale di Aliseo**,
scaricato da `https://meteo-consensus-app-1.vercel.app/` e servito
byte-identico dal server Rust (solo un commento HTML aggiunto in
testa a `index.html`). Stessa grafica, stesse sezioni, stesso
comportamento: la GUI è identica ad Aliseo per costruzione, non
una ricostruzione.

**Frontend incorporato nel binario (dalla 0.3.1).** I file di
`web/` (`index.html`, `manifest.json`, `sw.js`, `assets/*.js/*.css`)
sono incorporati nel binario Rust in fase di compilazione con
`rust-embed`: il server li serve dalla memoria, senza leggere nessun
file a runtime e senza dipendere dalla working directory. Perché:
la 0.3.0 serviva i file da disco (`ServeDir` su `web/`), ma su
Vercel il runtime Rust non include `web/` nel bundle serverless e
la working directory non è quella del progetto — il deploy era
`Ready` e `/health` funzionava, ma `/` mostrava solo una pagina
bianca "Frontend non trovato.". Con l'embedding questo non può più
succedere: se `web/` mancasse, fallisce la compilazione, non il
server a runtime. **PNG (dalla 0.3.2).** I PNG di `icons/`,
`splash/`, `app-icon/` e `apple-touch-icon.png` sono esclusi da
`rust-embed` perché il connettore GitHub rifiuta i file binari:
sono invece incorporati nel binario come stringhe base64 in
`src/png_assets.rs` (dati in `src/png_data/`, un file di testo
per gruppo, nessuno sopra ~630 KB), decodificati una sola volta a
runtime e serviti come `image/png` ai loro URL originali, prima
del fallback SPA. Prima della 0.3.2 quegli URL ricevevano
`index.html` (200 con 5.736 byte) invece del PNG vero, quindi
favicon, apple-touch-icon, icone PWA e splash erano rotti.

Il frontend è una SPA React: i dati li scarica **direttamente nel
browser** da Open-Meteo (19 modelli), Air Quality, RainViewer e
BigDataCloud — non passa dalle API Rust. Il server Rust serve solo
i file statici incorporati e il fallback SPA (percorsi sconosciuti
→ `index.html`).

**Località di default.** La SPA ricorda la località in
`localStorage` (chiave `meteo_active_location_v3`), che è
per-origine: su una visita nuova ad ATOMS la località è Roma
(primo elemento dell'elenco interno), come su una visita nuova
ad Aliseo; la Lissone salvata su Aliseo non si trasferisce.
Basta scegliere Lissone una volta nella ricerca di ATOMS e resta
salvata per l'origine ATOMS. Non si può forzare dal server senza
modificare il bundle Aliseo (i parametri URL supportati sono solo
`?gps=1` e `?search=1`), quindi il bundle resta byte-identico.

Le API Rust restano disponibili in parallelo (vedi sotto): sono la
parte Rust di ATOMS, con il consenso a mediana su 21 modelli, e la
CLI funziona come prima. La vecchia pagina renderizzata dal server
Rust (v0.2.x) è stata rimossa: il codice è ancora in `src/server.rs`
(`render_home`, non usato) per riferimento, ma non viene più servito.

Per aggiornare il frontend a una nuova versione di Aliseo, riscarica
`web/` dall'origine e ricompila: i nomi dei file con hash cambiano,
quindi vanno riscaricati tutti gli asset elencati in `index.html`
e nei bundle (lazy chunk compresi).

Rotte:

| Rotta | Descrizione |
|---|---|
| `GET /` | Frontend originale Aliseo (SPA). Il server non usa parametri: la SPA legge i suoi (?gps=1, ?search=1) e scarica i dati da Open-Meteo nel browser. |
| `GET /assets/*`, `/manifest.json`, `/sw.js` | File statici del frontend Aliseo (incorporati nel binario). |
| `GET /icons/*`, `/app-icon/*`, `/splash/*`, `/apple-touch-icon.png` | PNG originali Aliseo (incorporati come base64, vedi sopra). |
| `GET /health` | `{"status":"ok"}` |
| `GET /api/consensus?city=Roma&days=3` | Report JSON completo (corrente, giorni, oraria, 15 minuti, AQI, allerte, confidenza). Stessa base di `--json`, con campi aggiuntivi. |
| `GET /api/consensus?lat=45.4642&lon=9.19&days=2` | Report JSON per coordinate |
| `GET /api/search?q=Torino` | Suggerimenti di località (geocoding Open-Meteo) |
| `GET /api/nowcast?city=Lissone` | Precipitazioni a 15 minuti (consenso) |

Senza città né coordinate, `/api/consensus` usa Lissone di default
invece di dare errore. Le coordinate restituite sono quelle
geocodificate richieste (es. Lissone 45.61236, 9.23985), non il
punto di griglia del modello che Open-Meteo riporta nella risposta
(con più modelli, 45.61236 diventava 45.5). Input non validi (`days` fuori 1–10, solo `lat`
senza `lon`) danno 400 con `{"error": "..."}`; errori di Open-Meteo
danno 502. `GET /` serve sempre il frontend Aliseo, senza chiamare
Open-Meteo dal server.

### Deploy su Vercel

Il progetto include un `Dockerfile` multi-stage alla radice: Vercel,
quando non rileva altri framework, seleziona il preset **Container**,
compila l'immagine e la esegue come Function HTTP. Il Dockerfile
copia `web/` (il frontend Aliseo) nello stage di build, perché
`rust-embed` ne ha bisogno in fase di compilazione; a runtime il
server non legge più nessun file statico da disco (il frontend è
dentro il binario). Il container
ascolta sulla porta 80 o su quella in `PORT` (`ENV PORT=80` nel
Dockerfile, ma il valore dell'ambiente a runtime ha la precedenza).

```bash
# In locale (se Docker è installato)
docker build -t atoms-test .
docker run -p 3001:80 atoms-test
# poi apri http://127.0.0.1:3001/
```

Non c'è un `vercel.json`: per un singolo servizio container è
sufficiente il `Dockerfile` alla radice (documentazione Vercel: il
`Dockerfile` viene rilevato e servito come Function). La forma
`services` in `vercel.json` serve per più servizi e resterebbe interna
senza rewrite, quindi non è stata aggiunta. Se nel progetto Vercel
fosse ancora selezionato un altro preset, scegli **Container** nelle
impostazioni del progetto.

## Come viene calcolato il consenso

Per ogni variabile e ogni giorno/ora, ATOMS raccoglie un valore per modello
e calcola:

- **mediana** — valore centrale, robusto rispetto a un modello fuori scala
- **media** — media aritmetica
- **min / max** — intervallo tra i modelli
- **spread** — `max - min`
- **accordo** — `1 - spread / scala`, limitato a 0..1 (1 = modelli d'accordo)
- **confidenza** — `alta` (accordo ≥ 0,8), `media` (≥ 0,5), `bassa` (altrimenti)

Le scale di riferimento sono: 10 °C per le temperature, 10 mm per le
precipitazioni, 50 punti % per la probabilità di precipitazione,
20 km/h per il vento.

Dettaglio tecnico: con 2+ modelli Open-Meteo suffissa ogni chiave con il
nome del modello (es. `temperature_2m_max_ecmwf_ifs025`); con un solo
modello non c'è suffisso. ATOMS gestisce entrambi i casi leggendo le
chiavi in modo generico, senza strutture fisse per i nomi suffissati.

## Sviluppo

```bash
cargo test
cargo build --release
```

## Licenza

MIT — Copyright 2026 Thegenius08. Vedi `LICENSE`.
