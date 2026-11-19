//! Shared detail noise (D-12): hand-written gradient noise over the splitmix
//! hash, using floor, multiply and add only, so output is bit-identical on every
//! platform. Used by crust (coast roughness), relief (detail noise) and
//! tectonics (outline warps).

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(cell: (i32, i32)) -> Vec<f64> {
        (0..64 * 64)
            .map(|i| {
                let (x, z) = (f64::from(i % 64), f64::from(i / 64));
                fbm(7, 0x5445_5354, cell, 5, 2.0, 0.5, x * 0.37, z * 0.37)
            })
            .collect()
    }

    #[test]
    fn fbm_is_bounded_varied_and_repeatable() {
        let a = grid((1, -2));
        assert!(a.iter().all(|v| (-1.0..=1.0).contains(v)));
        let (lo, hi) = a
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        assert!(hi - lo > 0.1, "fbm is not constant: {lo}..{hi}");
        let b = grid((1, -2));
        assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()));
        let other = grid((0, 0));
        assert!(
            a.iter().zip(&other).any(|(x, y)| x != y),
            "the cell salts the hash"
        );
    }

    #[test]
    fn smoothstep_clamps_and_eases() {
        assert_eq!(smoothstep(-1.0), 0.0);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(2.0), 1.0);
    }
}
