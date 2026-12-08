use clap::{Parser, Subcommand};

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
        default_value = "ecmwf_ifs025,ecmwf_aifs025,ecmwf_ifs,gfs_seamless,ncep_gfs_global,icon_seamless,dwd_icon_global,dwd_icon_eu,meteofrance_seamless,meteofrance_arpege_europe,gem_seamless,cmc_gem_gdps,ukmo_seamless,jma_seamless,jma_gsm,kma_seamless,metno_seamless,knmi_seamless,dmi_seamless,cma_grapes_global,bom_access_global"
    )]
    pub models: String,

    /// Output in JSON invece che tabella leggibile
    #[arg(long)]
    pub json: bool,

    /// Mostra anche il consenso orario (temperature, probabilità precipitazioni, vento)
    #[arg(long)]
    pub hourly: bool,

    /// Avvia il server web invece della CLI (come `atoms serve`)
    #[arg(long)]
    pub serve: bool,

    /// Porta del server web (default: env PORT, altrimenti 3000)
    #[arg(long)]
    pub port: Option<u16>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

/// Sottocomandi. `serve` è l'equivalente di `--serve`.
#[derive(Subcommand, Debug, Clone)]
pub enum Commands {
    /// Avvia il server web (HTTP) per Vercel / uso locale
    Serve {
        /// Porta del server web (default: env PORT, altrimenti 3000)
        #[arg(long)]
        port: Option<u16>,
    },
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

    /// Modalità server richiesta esplicitamente (`--serve` o `serve`).
    pub fn serve_requested(&self) -> bool {
        self.serve || matches!(self.command, Some(Commands::Serve { .. }))
    }

    /// Porta richiesta esplicitamente, se presente.
    pub fn requested_port(&self) -> Option<u16> {
        if let Some(Commands::Serve { port }) = self.command {
            if port.is_some() {
                return port;
            }
        }
        self.port
    }

    /// Porta effettiva del server: --port / `serve --port` > env PORT > 3000.
    /// La variabile PORT viene letta a runtime, quindi in container
    /// (Dockerfile: ENV PORT=80) vince il valore dell'ambiente.
    pub fn effective_port(&self) -> u16 {
        if let Some(p) = self.requested_port() {
            return p;
        }
        if let Ok(v) = std::env::var("PORT") {
            if let Ok(p) = v.trim().parse::<u16>() {
                return p;
            }
        }
        3000
    }

    /// Ha senso avviare il server? Esplicito con --serve / `serve`,
    /// oppure automatico quando PORT è impostata e non è stata data
    /// nessuna posizione: è il caso Vercel, che avvia il binario
    /// senza argomenti ma con PORT impostata. Prima, senza argomenti,
    /// la CLI usciva con errore e Vercel rispondeva 500.
    pub fn should_auto_serve(&self) -> bool {
        if self.serve_requested() {
            return true;
        }
        std::env::var("PORT").is_ok()
            && self.city.is_none()
            && self.lat.is_none()
            && self.lon.is_none()
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if !(1..=7).contains(&self.days) {
            anyhow::bail!("--days deve essere tra 1 e 7 (ricevuto {})", self.days);
        }
        if self.model_list().is_empty() {
            anyhow::bail!("--models non deve essere vuoto");
        }
        // In modalità server la posizione non è obbligatoria:
        // la homepage usa Milano di default e /api/consensus anche.
        if self.serve_requested() {
            return Ok(());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Args {
        Args {
            lat: None,
            lon: None,
            city: None,
            days: 3,
            models: "ecmwf_ifs025,gfs_seamless".to_string(),
            json: false,
            hourly: false,
            serve: false,
            port: None,
            command: None,
        }
    }

    #[test]
    fn serve_flag_skips_location_validation() {
        let mut a = base();
        a.serve = true;
        assert!(a.validate().is_ok());
        assert!(a.serve_requested());
    }

    #[test]
    fn serve_subcommand_skips_location_validation() {
        let mut a = base();
        a.command = Some(Commands::Serve { port: Some(4000) });
        assert!(a.validate().is_ok());
        assert_eq!(a.effective_port(), 4000);
    }

    #[test]
    fn cli_without_location_still_fails_validation() {
        let a = base();
        assert!(a.validate().is_err());
    }

    #[test]
    fn effective_port_defaults_to_3000_without_env() {
        // Non toccare PORT qui: il test gira senza PORT impostata
        // nell'ambiente di `cargo test` (verificato da should_auto_serve).
        let a = base();
        if std::env::var("PORT").is_err() {
            assert_eq!(a.effective_port(), 3000);
        }
    }
}
