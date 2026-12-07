//! `tethys report --world --body-out DIR` (plan 02.7-05): every collision
//! belt's body from the history's thickness to the broad height, and the
//! convergence it absorbed, printed and written as `belts.csv`. The coarse
//! domain's thickness, continental fraction, orogeny code and age are written
//! beside it (little-endian f32 and u8, n x n) for offline checks.

use std::fmt::Write as _;
use std::path::Path;

use tethys_engine::report::body::{
    ABSORBED_CRUST_KM, ATTRIBUTE_KM, BODY_SMOOTH_KM, BeltBody, REACH_KM, STEPS, body_audit,
    spearman,
};
use tethys_engine::world::World;

/// p10, p50 and p90 of `values` (nearest rank); zeros when empty.
fn spread(values: &[f64]) -> [f64; 3] {
    if values.is_empty() {
        return [0.0; 3];
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    [0.1, 0.5, 0.9].map(|q| v[((v.len() - 1) as f64 * q).round() as usize])
}

/// Prints the audit and writes `belts.csv` and the domain fields into `dir`.
pub fn write(world: &World, seed: u64, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let audit = body_audit(world).ok_or("the world domain is not 2-3-5 smooth")?;
    let rule = format!(
        "collision episodes with at least 10 collision-coded coarse cells in the playable \
         square; peak = p90 and median = p50 over those seed cells; width = the patch at or \
         above half the peak grown from the seeds (at most {REACH_KM:.0} km), four times its \
         cells' mean distance to its edge; steps: raw Airy = isostasy on the history's own \
         thickness, smoothed crust = on the broad pass's smoothed crust fields, flexed = with \
         the world flexure, broad height = the broad surface averaged per 4.8 km cell, body = \
         that surface (sea at 0 m) smoothed to {BODY_SMOOTH_KM:.0} km at half maximum; \
         absorbed = overlap thickening placed from the pair's consumed crust within \
         {ATTRIBUTE_KM:.0} km of the seeds over {ABSORBED_CRUST_KM:.0} km of crust"
    );
    println!(
        "body overlap: of the continental crust the overlaps consumed, {:.1} % was placed as \
         thickening, {:.1} % returned to the mantle ({:.1} % still counted as the stiff \
         rule's virtual fill) [history overlap budget]",
        100.0 * audit.placed_share,
        100.0 * audit.returned_share,
        100.0 * audit.fill_share
    );
    let mut csv = String::from(
        "seed,event,plate_a,plate_b,active,contact_myr,ended_myr,seeds,thick_p90_km,thick_p50_km,\
         hist_thick_p90_km,summit_m,placed_km3,absorbed_km2,excess_km3",
    );
    for s in STEPS {
        let s = s.replace(' ', "_");
        write!(csv, ",{s}_peak_m,{s}_median_m,{s}_width_km").expect("string");
    }
    csv.push('\n');
    for b in &audit.belts {
        write!(
            csv,
            "{seed},{},{},{},{},{:.1},{:.1},{},{:.2},{:.2},{:.2},{:.0},{:.0},{:.0},{:.0}",
            b.event,
            b.plates.0,
            b.plates.1,
            u8::from(b.active),
            b.contact_myr,
            b.ended_myr,
            b.seeds,
            b.thickness_km[0],
            b.thickness_km[1],
            b.history_thickness_km,
            b.summit_m,
            b.placed_km3,
            b.absorbed_km2,
            b.excess_km3
        )
        .expect("string");
        for s in &b.steps {
            write!(csv, ",{:.0},{:.0},{:.1}", s.peak_m, s.median_m, s.width_km).expect("string");
        }
        csv.push('\n');
        let steps: Vec<String> = STEPS
            .iter()
            .zip(&b.steps)
            .map(|(name, s)| {
                format!(
                    "{name} {:.0}/{:.0} m, {:.0} km",
                    s.peak_m, s.median_m, s.width_km
                )
            })
            .collect();
        println!(
            "body belt {} (plates {}-{}): {}, {:.0} Myr in contact{}; {} seed cells; crust p90/p50 \
             {:.1}/{:.1} km; absorbed {:.0} km2 ({:.0} km3 placed), present excess {:.0} km3; \
             peak/median, width: {} [{rule}]",
            b.event,
            b.plates.0,
            b.plates.1,
            if b.active { "active" } else { "relict" },
            b.contact_myr,
            if b.active {
                String::new()
            } else {
                format!(", ended {:.0} Myr ago", b.ended_myr)
            },
            b.seeds,
            b.thickness_km[0],
            b.thickness_km[1],
            b.absorbed_km2,
            b.placed_km3,
            b.excess_km3,
            steps.join("; ")
        );
    }
    for (label, keep) in [
        (
            "active",
            &(|b: &BeltBody| b.active) as &dyn Fn(&BeltBody) -> bool,
        ),
        ("relict", &|b: &BeltBody| !b.active),
        ("all", &|_: &BeltBody| true),
    ] {
        let belts: Vec<&BeltBody> = audit.belts.iter().filter(|b| keep(b)).collect();
        let absorbed: Vec<f64> = belts.iter().map(|b| b.absorbed_km2).collect();
        let parts: Vec<String> = STEPS
            .iter()
            .enumerate()
            .map(|(k, name)| {
                let peak: Vec<f64> = belts.iter().map(|b| f64::from(b.steps[k].peak_m)).collect();
                let width: Vec<f64> = belts
                    .iter()
                    .map(|b| f64::from(b.steps[k].width_km))
                    .collect();
                let (p, w) = (spread(&peak), spread(&width));
                format!(
                    "{name}: peak {:.0}/{:.0}/{:.0} m, width {:.0}/{:.0}/{:.0} km, rho with \
                     absorbed {:+.2} / {:+.2}",
                    p[0],
                    p[1],
                    p[2],
                    w[0],
                    w[1],
                    w[2],
                    spearman(&absorbed, &peak),
                    spearman(&absorbed, &width)
                )
            })
            .collect();
        let a = spread(&absorbed);
        println!(
            "body summary, {label} belts ({}): absorbed {:.0}/{:.0}/{:.0} km2; {} [p10/p50/p90 \
             across belts; rho = Spearman rank correlation of absorbed convergence with the \
             peak / the width; {rule}]",
            belts.len(),
            a[0],
            a[1],
            a[2],
            parts.join("; ")
        );
    }
    std::fs::write(dir.join("belts.csv"), csv).map_err(|e| format!("belts.csv: {e}"))?;
    let h = &world.history;
    // The continental crust before and after the belt bodies (the 02.6 gate
    // reads the history's).
    let continental: Vec<usize> = (0..h.n * h.n)
        .filter(|&c| h.crust_type[c] == tethys_engine::stages::tectonics::history::CONTINENTAL)
        .collect();
    let crust = |t: &[f64]| {
        let v: Vec<f64> = continental.iter().map(|&c| t[c] / 1000.0).collect();
        spread(&v)
    };
    let own = crust(&h.present.thickness);
    let floated = if world.broad.body_thickness_m.is_empty() {
        own
    } else {
        crust(&world.broad.body_thickness_m)
    };
    let volume = |t: &[f64]| continental.iter().map(|&c| t[c]).sum::<f64>();
    let change = if world.broad.body_thickness_m.is_empty() {
        0.0
    } else {
        volume(&world.broad.body_thickness_m) / volume(&h.present.thickness) - 1.0
    };
    println!(
        "body crust: continental crust p10/p50/p90 history {:.1}/{:.1}/{:.1} km, floated by the \
         broad pass {:.1}/{:.1}/{:.1} km; volume change {change:.2e} [coarse continental cells of \
         the wrapped domain; floated = the belt bodies' crust under belts.body = sheet, else the \
         history's]",
        own[0], own[1], own[2], floated[0], floated[1], floated[2]
    );
    let f32s =
        |v: &[f64]| -> Vec<u8> { v.iter().flat_map(|&x| (x as f32).to_le_bytes()).collect() };
    for (name, bytes) in [
        ("thickness.f32", f32s(&h.present.thickness)),
        ("continental.f32", f32s(&h.continental_fraction)),
        ("orogeny_age.f32", f32s(&h.present.orogeny_age)),
        ("orogeny_type.u8", h.present.orogeny_type.clone()),
        ("crust_type.u8", h.crust_type.clone()),
    ] {
        std::fs::write(dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
    }
    // Land above sea on the whole wrapped domain with the history's crust
    // and with the thin sheet's (the world's body when it built one, else
    // the sheet run here with the world's `belts` settings): the playable
    // square's land share is on the report's `land share` line.
    let sheet_crust = if world.broad.body_thickness_m.is_empty() {
        let p = tethys_engine::world::belts::BeltParams {
            body: tethys_engine::world::belts::Body::Sheet,
            ..world.config.broad.belts.clone()
        };
        tethys_engine::world::belts::spread(h, &p)?
    } else {
        world.broad.body_thickness_m.clone()
    };
    let cell_km = h.cell_m / 1000.0;
    let domain_km2 = (h.n * h.n) as f64 * cell_km * cell_km;
    let mut lines = Vec::new();
    for (name, t) in [
        ("history crust (legacy body)", &h.present.thickness),
        ("sheet body crust", &sheet_crust),
    ] {
        let elevation = tethys_engine::stages::broad::domain_structural_elevation_with(
            h,
            &world.config.broad.crust,
            t,
        )
        .ok_or("the world domain is not 2-3-5 smooth")?;
        let land: Vec<bool> = elevation.iter().map(|&m| m > 0.0).collect();
        let l = tethys_engine::report::breathe::Landscape::of(&land, h.n, cell_km, None);
        lines.push(format!(
            "{name}: land {:.2} % ({:.0} km2), {} continents, largest {:.1} % of the land",
            100.0 * l.land_km2 / domain_km2,
            l.land_km2,
            l.continents,
            100.0 * l.largest_share
        ));
    }
    let continental_km2 = h
        .crust_type
        .iter()
        .filter(|&&t| t == tethys_engine::stages::tectonics::history::CONTINENTAL)
        .count() as f64
        * cell_km
        * cell_km;
    println!(
        "body land (whole domain): {}; continental crust {:.0} km2 ({:.2} % of the domain) \
         [coarse structural elevation above 0 m (isostasy, flexure, dynamic topography, as on \
         the far-seam line) on the {cell_km:.1} km cells of the whole wrapped domain, with the \
         history's crust and with the thin sheet's; continents at least 40000 km2, \
         4-connected across the wrap; the sheet holds the coast, so continental crust is the \
         same]",
        lines.join("; "),
        continental_km2,
        100.0 * continental_km2 / domain_km2
    );
    println!(
        "body fields: {} x {} coarse domain cells of {:.1} km written to {}",
        h.n,
        h.n,
        h.cell_m / 1000.0,
        dir.display()
    );
    Ok(())
}
