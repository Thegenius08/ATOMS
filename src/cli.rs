use clap::Parser;

/// ATOMS — meteo consensus: previsioni da più modelli Open-Meteo,
/// aggregate in un consenso (mediana, media, spread, accordo).
#[derive(Parser, Debug, Clone)]
#[command(name = "atoms", version, about = "Meteo consensus in Rust (Open-Meteo, multi-modello)")]
pub struct Args {
    /// Latitudine (richiede anche --lon)
    #[arg(long)]
    pub lat: Option<f64>,

    /// Longitudine (richiede anche --lat)
    #[arg(long)]
    pub lon: Option<f64>,

    /// Nome città, risolto con Open-Meteo Geocoding (es. Roma, Milano)
    #[arg(long)]
    pub city: Option<String>,

    /// Giorni di previsione (1-7)
    #[arg(long, default_value_t = 3)]
    pub days: u8,

    /// Modelli, separati da virgola
    #[arg(
        long,
        default_value = "ecmwf_ifs025,gfs_seamless,icon_seamless,meteofrance_seamless"
    )]
    pub models: String,

    /// Output in JSON invece che tabella leggibile
    #[arg(long)]
    pub json: bool,

    /// Mostra anche il consenso orario (temperature, probabilità precipitazioni, vento)
    #[arg(long)]
    pub hourly: bool,
}

impl Args {
    /// Modelli richiesti, ripuliti e senza duplicati (mantenendo l'ordine).
    pub fn model_list(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for m in self.models.split(',') {
            let m = m.trim().to_string();
            if !m.is_empty() && !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if !(1..=7).contains(&self.days) {
            anyhow::bail!("--days deve essere tra 1 e 7 (ricevuto {})", self.days);
        }
        if self.model_list().is_empty() {
            anyhow::bail!("--models non deve essere vuoto");
        }
        match (&self.city, self.lat, self.lon) {
            (Some(_), Some(_), Some(_)) => {
                anyhow::bail!("usa --city oppure --lat/--lon, non entrambi");
            }
            (Some(_), _, _) => Ok(()),
            (None, Some(_), Some(_)) => Ok(()),
            (None, _, _) => {
                anyhow::bail!("serve --city <nome> oppure --lat <val> --lon <val>");
            }
        }
    }
}
