//! `tethys report --world --rifts-out DIR` (plan 02.7-07, diagnostic only):
//! the rift audit (`tethys_engine::report::rifts`) printed by rift age, and
//! written into DIR, per seed:
//! - `s<seed>_rifts.csv`: the audit's rows (one per age bin, then all);
//! - `s<seed>_rift_age.f32` and `s<seed>_rift_beta.f32`: the rift land cells
//!   of the playable square at the coarse cell (4.8 km), NaN elsewhere, in the
//!   preview's `TPRV` layout (u32 layout 1, u32 side, f32 cell metres, then
//!   side x side f32, row-major, little-endian).
//!
//! Nothing here changes a world.

use std::fmt::Write as _;
use std::path::Path;

use tethys_engine::report::rifts::{AROUND_KM, RiftAudit, RiftBin, Spread, rift_audit};
use tethys_engine::world::World;

/// A `side` x `side` field in the preview's `TPRV` layout.
fn tprv(side: usize, cell_m: f32, values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + 4 * values.len());
    out.extend_from_slice(b"TPRV");
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(side as u32).to_le_bytes());
    out.extend_from_slice(&cell_m.to_le_bytes());
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn label(b: &RiftBin) -> String {
    if b.age_myr.1.is_infinite() && b.age_myr.0 == 0.0 {
        "all".to_owned()
    } else if b.age_myr.1.is_infinite() {
        format!("{:.0}+ Myr", b.age_myr.0)
    } else {
        format!("{:.0}-{:.0} Myr", b.age_myr.0, b.age_myr.1)
    }
}

fn p(s: &Spread) -> String {
    format!("{:.0}/{:.0}/{:.0}", s[0], s[1], s[2])
}

/// Prints the audit and writes its files into `dir`.
pub fn write(world: &World, seed: u64, dir: &Path) -> Result<RiftAudit, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let audit = rift_audit(world);
    let all = audit.bins.last().cloned().unwrap_or_default();
    let share = |k: usize| 100.0 * k as f64 / audit.land.max(1) as f64;
    println!(
        "rift audit: rift land {:.1} % of land ({} of {} coarse cells of 4.8 km in the square), \
         rift cells below sea {} ({:.1} % of rift cells; their beta p10/p50/p90 {:.2}/{:.2}/{:.2}, \
         history crust {:.1}/{:.1}/{:.1} km) [rift code 3 on continental crust; beta \
         = exp(-strain); around = mean height of non-rift land within {AROUND_KM:.0} km; Airy on \
         the history's and the body's crust against the crust reference; McKenzie = Airy on the \
         pre-rift crust less initial and thermal subsidence (world::rifts), air-loaded]",
        share(all.land),
        all.land,
        audit.land,
        all.drowned,
        100.0 * all.drowned as f64 / (all.land + all.drowned).max(1) as f64,
        audit.drowned_beta[0],
        audit.drowned_beta[1],
        audit.drowned_beta[2],
        audit.drowned_thickness_km[0],
        audit.drowned_thickness_km[1],
        audit.drowned_thickness_km[2],
    );
    let mut csv = String::from(
        "seed,bin,land_cells,rift_land_share,drowned_cells,age_p50,beta_p10,beta_p50,beta_p90,\
         thick_hist_km_p50,thick_body_km_p50,airy_hist_m_p50,airy_body_m_p50,crust_m_p50,\
         height_m_p10,height_m_p50,height_m_p90,around_m_p50,below_around_m_p10,\
         below_around_m_p50,below_around_m_p90,mckenzie_m_p50,filled_cells\n",
    );
    for b in &audit.bins {
        println!(
            "rift audit {}: {:.1} % of rift land ({} cells, {} below sea, {} in a filled basin); beta p10/p50/p90 \
             {:.2}/{:.2}/{:.2}; crust p10/p50/p90 history {:.1}/{:.1}/{:.1} km, body p50 {:.1} km; floor p10/p50/p90, m: \
             Airy history {}, Airy body {}, crust stage {}, height {}; around p50 {:.0} m; height \
             - around {}; McKenzie {}",
            label(b),
            100.0 * b.land as f64 / all.land.max(1) as f64,
            b.land,
            b.drowned,
            b.filled,
            b.beta[0],
            b.beta[1],
            b.beta[2],
            b.thickness_history_km[0],
            b.thickness_history_km[1],
            b.thickness_history_km[2],
            b.thickness_body_km[1],
            p(&b.airy_history_m),
            p(&b.airy_body_m),
            p(&b.crust_m),
            p(&b.height_m),
            b.around_m[1],
            p(&b.below_around_m),
            p(&b.mckenzie_m),
        );
        writeln!(
            csv,
            "{seed},{},{},{:.4},{},{:.1},{:.3},{:.3},{:.3},{:.2},{:.2},{:.0},{:.0},{:.0},{:.0},\
             {:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{:.0},{}",
            label(b),
            b.land,
            share(b.land) / 100.0,
            b.drowned,
            b.age[1],
            b.beta[0],
            b.beta[1],
            b.beta[2],
            b.thickness_history_km[1],
            b.thickness_body_km[1],
            b.airy_history_m[1],
            b.airy_body_m[1],
            b.crust_m[1],
            b.height_m[0],
            b.height_m[1],
            b.height_m[2],
            b.around_m[1],
            b.below_around_m[0],
            b.below_around_m[1],
            b.below_around_m[2],
            b.mckenzie_m[1],
            b.filled,
        )
        .expect("string");
    }
    let path = dir.join(format!("s{seed}_rifts.csv"));
    std::fs::write(&path, csv).map_err(|e| format!("{}: {e}", path.display()))?;
    let side = audit.side;
    let cell_m = world.history.cell_m as f32;
    let (mut age, mut beta) = (vec![f32::NAN; side * side], vec![f32::NAN; side * side]);
    for c in &audit.cells {
        age[c.square] = c.age_myr as f32;
        beta[c.square] = c.beta as f32;
    }
    for (name, field) in [("rift_age", &age), ("rift_beta", &beta)] {
        let path = dir.join(format!("s{seed}_{name}.f32"));
        std::fs::write(&path, tprv(side, cell_m, field))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(audit)
}
