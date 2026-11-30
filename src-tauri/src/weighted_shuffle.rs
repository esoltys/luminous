//! Weighted random order: the one sampler behind Radio, Auto Continue, the
//! mixes (`song_mix`) and the Familiar / Discover / Deep Cuts population
//! modes (`collection`).

use rand::RngExt;

/// Orders `items` by weighted random sampling without replacement
/// (Efraimidis–Spirakis): each item draws the key `ln(u) / weight` with `u`
/// uniform in (0, 1], and the highest key goes first. Any prefix is then an
/// exact weighted sample: the next item is chosen with probability
/// proportional to its weight among those left. Equal weights give a uniform
/// shuffle. Weights must be positive and finite.
///
/// Draws one random number per item, in input order. A stable sort of the
/// result keeps each subset an exact weighted sample of itself, so callers
/// that rank groups ahead of each other can sort by group afterwards.
pub fn weighted_shuffle<T>(
    items: impl IntoIterator<Item = T>,
    mut weight: impl FnMut(&T) -> f64,
    rng: &mut impl rand::Rng,
) -> Vec<T> {
    let mut keyed: Vec<(f64, T)> = items
        .into_iter()
        .map(|item| {
            let w = weight(&item);
            debug_assert!(
                w > 0.0 && w.is_finite(),
                "sampling weight must be positive and finite, got {w}"
            );
            // `random` is in [0, 1), so this is in (0, 1] and `ln` is finite.
            let u = 1.0 - rng.random::<f64>();
            (u.ln() / w, item)
        })
        .collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    keyed.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn first_place_follows_weight() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut heavy_first = 0;
        for _ in 0..4000 {
            let order = weighted_shuffle([("light", 1.0), ("heavy", 3.0)], |i| i.1, &mut rng);
            heavy_first += usize::from(order[0].0 == "heavy");
        }
        // Expected 3000 (3 / (1 + 3) of 4000).
        assert!((2800..3200).contains(&heavy_first), "{heavy_first}");
    }

    #[test]
    fn keeps_every_item_once() {
        let mut rng = StdRng::seed_from_u64(2);
        let mut order = weighted_shuffle(0..50, |_| 1.0, &mut rng);
        order.sort_unstable();
        assert_eq!(order, (0..50).collect::<Vec<_>>());
    }
}
