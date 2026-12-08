# ATOMS — meteo consensus

**ATOMS** è un'app a riga di comando in Rust che confronta le previsioni di
più modelli meteorologici e ne calcola un **consenso**: per ogni giorno (e,
se richiesto, per ogni ora) aggrega i valori di tutti i modelli con mediana,
media, minimo, massimo, spread e un indice di accordo.

Dati: [Open-Meteo](https://open-meteo.com/) — Forecast API e Geocoding API.
**Non serve nessuna chiave API.**

## Modelli

Di default vengono usati 4 modelli:

- `ecmwf_ifs025` — ECMWF IFS (0.25°)
- `gfs_seamless` — GFS (NOAA)
- `icon_seamless` — ICON (DWD)
- `meteofrance_seamless` — Météo-France

Puoi cambiarli con `--models`, ad esempio `--models ecmwf_ifs025,gfs_seamless`.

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
| `--models <lista>` | 4 modelli sopra | Modelli separati da virgola |
| `--json` | — | Output JSON invece della tabella |
| `--hourly` | — | Aggiunge il consenso orario (temperatura, probabilità precipitazioni, vento) |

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
