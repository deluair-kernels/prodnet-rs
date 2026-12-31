use prodnet_core::{
    Control,
    sam::{Sam, Scenario},
};
use serde_json::json;
use std::{fs::File, path::Path};

pub fn run(mut args: impl Iterator<Item = String>) -> super::Result<()> {
    let dir = args.next().ok_or("expected SAM directory")?;
    let scenario: Scenario = match args.next() {
        Some(path) if path == "-" => serde_json::from_reader(std::io::stdin().lock())?,
        Some(path) => serde_json::from_reader(File::open(path)?)?,
        None => Scenario::default(),
    };
    if args.next().is_some() {
        return Err("unexpected trailing arguments".into());
    }
    let sam = Sam::load(Path::new(&dir), &scenario)?;
    let c = Control::default();
    let domar = sam.network.domar(&sam.final_shares, c)?;
    let equilibrium = sam.economy.solve_with_transfers(c, &sam.transfers)?;
    let derivatives = if let Some(h) = scenario.hulten {
        let mut direction = vec![0.; sam.gross.len()];
        direction[sam.node(&h.region, &h.sector)?] = 1.;
        Some(
            sam.economy
                .hulten_with_transfers(&direction, h.step, c, &sam.transfers)?,
        )
    } else {
        None
    };
    let tiers = scenario.tiers.unwrap_or(8);
    let n = sam.gross.len();
    let failures: Vec<_> = (0..n).map(|i| vec![i]).collect();
    let mut losses = vec![0.; n * n];
    sam.firms()?.tier_losses(
        &failures,
        tiers,
        std::thread::available_parallelism()?.get(),
        &mut losses,
    )?;
    let total = sam.gross.iter().sum::<f64>();
    let scores: Vec<_> = losses
        .chunks_exact(n)
        .map(|row| row.iter().zip(&sam.gross).map(|(x, w)| x * w).sum::<f64>() / total)
        .collect();
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "regions":sam.regions, "sectors":sam.sectors, "gross":sam.gross,
            "transfers":sam.transfers,"final_shares":sam.final_shares,
            "domar":domar,"tiers":tiers,"baseline_single_failure_loss":scores,
            "equilibrium":equilibrium,"hulten":derivatives
        }))?
    );
    Ok(())
}
