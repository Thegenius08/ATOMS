# ATOMS — meteo consensus

**ATOMS** è un'app meteo multi-modello in Rust, ispirata ad Aliseo: confronta
le previsioni di più modelli meteorologici e ne calcola un **consenso**: per
ogni giorno (e, se richiesto, per ogni ora) aggrega i valori di tutti i
modelli con mediana, media, minimo, massimo, spread e un indice di accordo.

Funziona come CLI e come server web (pagina stile Aliseo: hero, oraria,
nowcast, 10 giorni con grafico, schede ambientali, mappa con radar).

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

### Pagina web (stile Aliseo)

Pagina unica in italiano, schede in vetro scuro, località di default
**Lissone** (come Aliseo; senza parametri usa Lissone, non Milano):

- **Header**: logo ATOMS, cambio °C/°F, Cerca località, Posizione GPS, Come Funziona, Accessibilità, Allerte (con conteggio), Impostazioni (tema chiaro/scuro/auto, Liquid Glass, intensità vetro, salvate nel browser); pulsante "Torna in alto" in basso a destra
- **Hero**: temperatura attuale gigante, condizione, percepita, max/min di oggi, barra del consenso con i modelli usati, preferiti, aggiorna
- **Allerte meteo**: derivate dai dati (gelate se min ≤ 0°C, nebbia se visibilità < 1000 m o umidità ≥ 95%, vento se raffiche ≥ 50 km/h, pioggia se probabilità ≥ 70%) — nessuna allerta inventata
- **Forecast Confidence**: punteggio /100 dall'accordo medio dei modelli, dispersione, rischio
- **Previsione oraria**: prossime 24h, oggi, domani e giorni successivi; ogni ora icona, temperatura, probabilità di precipitazione e affidabilità
- **Nowcast precipitazioni**: barre ogni 15 minuti per le prossime 12 ore
- **Previsioni a 10 giorni**: tabella + grafico SVG (media/max/min) con statistiche
- **Schede ambientali**: UV massimo (con intervallo tra i modelli che lo restituiscono), vento e raffiche (direzione, gradi), alba/tramonto, umidità e punto di rugiada, pressione di superficie e a livello del mare, qualità aria (AQI europeo, PM2.5, PM10)
- **Mappa**: Leaflet + OpenStreetMap con radar RainViewer e interruttore Satellite; tocca un punto per le previsioni di quel punto. Nota: le tessere radar RainViewer sono reali solo fino a zoom 7 (da zoom 8 in su il server restituisce un segnaposto "Zoom Level Not Supported"), quindi la mappa parte a zoom 7 e il layer radar ha `maxZoom: 7`; il percorso delle tessere è quello restituito dall'API RainViewer (`radar.past[].path`), non il timestamp.
- **Ricerca**: modale con suggerimenti (via `/api/search`), zone salvate (Lissone, Milano, Lecco, Como, Torino, Roma), preferiti

La pagina è renderizzata dal server: il contenuto principale funziona
anche senza JavaScript; JS serve per ricerca, mappa, cambio unità e tema.

Rotte:

| Rotta | Descrizione |
|---|---|
| `GET /` | Pagina Aliseo-like. Parametri: `?city=`, `?lat=&lon=`, `?days=` (default 10, 1–10). Senza parametri usa Lissone. |
| `GET /health` | `{"status":"ok"}` |
| `GET /api/consensus?city=Roma&days=3` | Report JSON completo (corrente, giorni, oraria, 15 minuti, AQI, allerte, confidenza). Stessa base di `--json`, con campi aggiuntivi. |
| `GET /api/consensus?lat=45.4642&lon=9.19&days=2` | Report JSON per coordinate |
| `GET /api/search?q=Torino` | Suggerimenti di località (geocoding Open-Meteo) |
| `GET /api/nowcast?city=Lissone` | Precipitazioni a 15 minuti (consenso) |

Senza città né coordinate, `/` e `/api/consensus` usano Lissone di default
invece di dare errore. Input non validi (`days` fuori 1–10, solo `lat`
senza `lon`) danno 400 con `{"error": "..."}`; errori di Open-Meteo
danno 502.

### Deploy su Vercel

Il progetto include un `Dockerfile` multi-stage alla radice: Vercel,
quando non rileva altri framework, seleziona il preset **Container**,
compila l'immagine e la esegue come Function HTTP. Il container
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
