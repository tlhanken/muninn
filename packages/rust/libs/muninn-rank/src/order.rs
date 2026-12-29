//! Orders and joins results.

use std::collections::BTreeMap;

/// How strongly the first results count when lists are joined. This is the
/// usual value for the method, reciprocal rank fusion.
const EVEN: usize = 60;

/// Joins lists, best first. What stands high in several lists comes first.
pub fn join(lists: &[Vec<String>]) -> Vec<String> {
    let mut scores: BTreeMap<&str, usize> = BTreeMap::new();
    for list in lists {
        // A name counts once for each list, at its best rank.
        let mut best = BTreeMap::new();
        for (rank, name) in list.iter().enumerate() {
            best.entry(name.as_str()).or_insert(rank);
        }
        for (name, rank) in best {
            // Whole numbers keep the order the same on every computer.
            *scores.entry(name).or_default() += 1_000_000 / (EVEN + rank);
        }
    }
    let mut order: Vec<_> = scores.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    order.into_iter().map(|(name, _)| name.to_owned()).collect()
}

/// The IDs whose numbers are at least `enough` alike to any part of the
/// question, best first. A long text has several vectors. Its best one counts.
pub fn nearest(
    question: &[Vec<f32>],
    numbers: Vec<(i64, Vec<u8>)>,
    enough: f32,
    limit: usize,
) -> Vec<i64> {
    let mut found: Vec<(f32, i64)> = Vec::new();
    for (id, numbers) in numbers {
        let alike = question.iter().map(|part| product(part, &numbers));
        let alike = alike.fold(f32::MIN, f32::max);
        if alike >= enough {
            found.push((alike, id));
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut ids: Vec<i64> = Vec::new();
    for (_, id) in found {
        if ids.len() < limit && !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// How alike two vectors of length one are.
fn product(a: &[f32], b: &[u8]) -> f32 {
    let (b, _) = b.as_chunks::<4>();
    let b = b.iter().map(|bytes| f32::from_le_bytes(*bytes));
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
