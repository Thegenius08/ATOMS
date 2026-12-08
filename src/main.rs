use anyhow::Result;
use atoms::cli::Args;
use clap::Parser;

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Modalità server: esplicita (`atoms serve` / `--serve`) oppure
    // automatica quando PORT è impostata e non è data nessuna posizione.
    // Quest'ultimo è il caso Vercel: il binario viene avviato senza
    // argomenti ma con PORT impostata, e prima usciva con errore 1.
    if args.should_auto_serve() {
        let port = args.effective_port();
        println!("ATOMS — server web in ascolto su http://0.0.0.0:{port}");
        println!("Rotte: /  /health  /api/consensus?city=Roma&days=3");
        return atoms::server::run(port).await;
    }

    args.validate()?;

    let models = args.model_list();
    let report = atoms::report::build_report(
        args.city.as_deref(),
        args.lat,
        args.lon,
        args.days,
        &models,
        args.hourly,
    )
    .await?;

    if args.json {
        atoms::output::print_json(&report)?;
    } else {
        atoms::output::print_human(&report);
    }
    Ok(())
}
