//! Weight normalization (job requisitions spec §5.3): turning any list of criterion weights into
//! integers of at least 1 that sum to exactly 100, never ranking a smaller weight above a larger
//! one. The AI Job Architect uses it on a proposal, and the editor's "Normalize to 100" action
//! mirrors it.
//!
//! Exact integer arithmetic only: shares are compared through their remainders, never through
//! floating point.

/// The sum every normalized list has.
pub const TOTAL: u8 = 100;

/// The most weights a list may have (the most criteria a job may have).
pub const MAX_WEIGHTS: usize = 20;

/// Normalizes `weights` (1 to 20 non-negative integers) to integers of at least 1 that sum to
/// exactly 100 (spec §5.3):
///
/// - an all-zero input is treated as all ones;
/// - the inputs below the smallest threshold for which every other input's share,
///   `(100 − |S|) · w / W`, is at least 1 form the set `S` of small weights, and each gets 1;
/// - every other input gets the integer part of its share, and the units still missing go one
///   each to the largest remainders, ties to the earlier position.
///
/// An input whose values are all at least 1 and sum to 100 comes back unchanged.
///
/// # Panics
///
/// When `weights` is empty or has more than 20 values: a job has 1 to 20 criteria to normalize.
pub fn normalize_weights(weights: &[u32]) -> Vec<u8> {
    assert!(
        (1..=MAX_WEIGHTS).contains(&weights.len()),
        "normalize 1 to {MAX_WEIGHTS} weights"
    );
    let ones;
    let weights = if weights.iter().all(|&w| w == 0) {
        ones = vec![1; weights.len()];
        &ones[..]
    } else {
        weights
    };
    let total = u64::from(TOTAL);
    // The distinct values, ascending: the candidate thresholds. `S` is every input below the
    // threshold, so the smallest threshold that works is the first value `d` for which the
    // smallest input outside `S` (which is `d` itself) gets a share of at least 1.
    let mut distinct: Vec<u32> = weights.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    let (small, remaining, outside_sum) = distinct
        .iter()
        .find_map(|&threshold| {
            let small = weights.iter().filter(|&&w| w < threshold).count() as u64;
            let outside_sum: u64 = weights
                .iter()
                .filter(|&&w| w >= threshold)
                .map(|&w| u64::from(w))
                .sum();
            let remaining = total - small;
            (remaining * u64::from(threshold) >= outside_sum).then_some((
                threshold,
                remaining,
                outside_sum,
            ))
        })
        .expect("a threshold exists for at most 100 weights that are not all zero");
    let mut out: Vec<u64> = Vec::with_capacity(weights.len());
    let mut remainders: Vec<(u64, usize)> = Vec::new();
    for (position, &w) in weights.iter().enumerate() {
        if w < small {
            out.push(1);
        } else {
            let numerator = remaining * u64::from(w);
            out.push(numerator / outside_sum);
            remainders.push((numerator % outside_sum, position));
        }
    }
    let assigned: u64 = out.iter().sum();
    let missing = total - assigned;
    // Largest remainder first; among equal remainders, the earlier position first.
    remainders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for &(_, position) in remainders.iter().take(missing as usize) {
        out[position] += 1;
    }
    out.into_iter()
        .map(|value| u8::try_from(value).expect("a weight is at most 100"))
        .collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The five examples of spec §5.3.
    #[test]
    fn the_spec_examples_hold() {
        assert_eq!(normalize_weights(&[50, 30, 30]), [46, 27, 27]);
        assert_eq!(normalize_weights(&[1, 1, 1]), [34, 33, 33]);
        assert_eq!(normalize_weights(&[1, 10_000]), [1, 99]);
        assert_eq!(normalize_weights(&[0, 0]), [50, 50]);
        assert_eq!(normalize_weights(&[10, 90]), [10, 90]);
    }

    #[test]
    fn edge_cases() {
        assert_eq!(normalize_weights(&[0]), [100]);
        assert_eq!(normalize_weights(&[7]), [100]);
        assert_eq!(normalize_weights(&[0, 5]), [1, 99]);
        assert_eq!(normalize_weights(&[u32::MAX; 20]), [5; 20]);
        assert_eq!(normalize_weights(&[0, u32::MAX]), [1, 99]);
        // Twenty weights where nineteen are tiny: each tiny one still gets 1.
        let mut weights = vec![1; 19];
        weights.push(10_000);
        let mut expected = vec![1; 19];
        expected.push(81);
        assert_eq!(normalize_weights(&weights), expected);
    }

    #[test]
    #[should_panic(expected = "normalize 1 to 20 weights")]
    fn an_empty_list_is_refused() {
        normalize_weights(&[]);
    }

    #[test]
    #[should_panic(expected = "normalize 1 to 20 weights")]
    fn more_than_twenty_weights_are_refused() {
        normalize_weights(&[1; 21]);
    }

    /// A list of `n` weights of at least 1 that sum to exactly 100.
    fn normalized_list() -> impl Strategy<Value = Vec<u32>> {
        (1usize..=MAX_WEIGHTS).prop_flat_map(|n| {
            // `n - 1` cut points in 1..100 split 100 into `n` positive parts.
            prop::sample::subsequence((1u32..100).collect::<Vec<_>>(), n - 1).prop_map(|cuts| {
                let mut bounds = vec![0];
                bounds.extend(cuts);
                bounds.push(100);
                let mut parts: Vec<u32> = bounds.windows(2).map(|w| w[1] - w[0]).collect();
                // Not always ascending.
                let middle = parts.len() / 2;
                parts.rotate_left(middle);
                parts
            })
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2048))]

        /// Spec §5.3 and S1 AC 7, for every list of 1 to 20 integers from 0 to 10,000.
        #[test]
        fn normalized_weights_sum_to_100_and_keep_the_order(
            weights in prop::collection::vec(0u32..=10_000, 1..=MAX_WEIGHTS),
        ) {
            let out = normalize_weights(&weights);
            prop_assert_eq!(out.len(), weights.len());
            prop_assert!(out.iter().all(|&w| w >= 1), "{:?} -> {:?}", weights, out);
            prop_assert_eq!(out.iter().map(|&w| u32::from(w)).sum::<u32>(), 100);
            for i in 0..weights.len() {
                for j in 0..weights.len() {
                    if weights[i] > weights[j] {
                        prop_assert!(out[i] >= out[j], "{:?} -> {:?}", weights, out);
                    }
                    if weights[i] == weights[j] {
                        prop_assert!(out[i].abs_diff(out[j]) <= 1, "{:?} -> {:?}", weights, out);
                    }
                }
            }
            prop_assert_eq!(normalize_weights(&weights), out, "deterministic");
        }

        /// An input that is already normalized comes back unchanged.
        #[test]
        fn a_normalized_list_is_returned_unchanged(weights in normalized_list()) {
            prop_assert_eq!(weights.iter().sum::<u32>(), 100);
            let out: Vec<u32> = normalize_weights(&weights).into_iter().map(u32::from).collect();
            prop_assert_eq!(out, weights);
        }
    }
}
