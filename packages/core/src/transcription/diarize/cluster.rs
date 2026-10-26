use kodama::{Method, linkage};
use petgraph::unionfind::UnionFind;
use simsimd::SpatialSimilarity;
use std::collections::HashMap;

use super::SegmentEmbedding;

/// Cluster speaker embeddings using hierarchical agglomerative clustering.
///
/// Returns a Vec of speaker IDs (0-indexed), one per input segment. Clusters
/// merge only while their complete-linkage cosine distance is below
/// `merge_threshold`, so the speaker count falls out of the audio rather than
/// being fixed in advance.
pub fn cluster_embeddings(
    segment_embeddings: &[SegmentEmbedding],
    merge_threshold: f64,
) -> Vec<usize> {
    let n = segment_embeddings.len();
    if n == 1 {
        return vec![0];
    }

    let mut condensed: Vec<f64> = Vec::with_capacity(n * (n - 1) / 2);
    for i in 0..n - 1 {
        for j in i + 1..n {
            condensed.push(cosine_distance(
                &segment_embeddings[i].embedding,
                &segment_embeddings[j].embedding,
            ));
        }
    }

    let dendrogram = linkage(&mut condensed, n, Method::Complete);
    let steps = dendrogram.steps();
    tracing::debug!(
        heights = ?steps.iter().map(|step| step.dissimilarity).collect::<Vec<_>>(),
        merge_threshold,
        "dendrogram merge heights"
    );

    // kodama creates new cluster IDs n..2n-1 at each step.
    // By using a UnionFind of size 2*n, we can map both operands and the new ID
    // into the same disjoint set. Petgraph handles the internal representative mapping.
    let mut uf = UnionFind::new(2 * n);

    // Complete linkage is monotone (merge heights never decrease), so every
    // merge below the threshold is a prefix of `steps`.
    for (step_idx, step) in steps
        .iter()
        .enumerate()
        .take_while(|(_, step)| step.dissimilarity < merge_threshold)
    {
        let new_cluster = n + step_idx;
        uf.union(step.cluster1, new_cluster);
        uf.union(step.cluster2, new_cluster);
    }

    let roots: Vec<usize> = (0..n).map(|i| uf.find(i)).collect();
    let mut label_map: HashMap<usize, usize> = HashMap::new();
    let mut next_label = 0usize;
    roots
        .iter()
        .map(|&root| {
            *label_map.entry(root).or_insert_with(|| {
                let l = next_label;
                next_label += 1;
                l
            })
        })
        .collect()
}

/// Cosine distance between two vectors: 1 - cos(a, b).
pub fn cosine_distance(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 1.0;
    }

    let is_zero_a = a.iter().all(|&x| x == 0.0);
    let is_zero_b = b.iter().all(|&x| x == 0.0);
    if is_zero_a || is_zero_b {
        return 1.0;
    }

    if a == b {
        return 0.0;
    }

    (f32::cosine(a, b).unwrap_or(1.0) as f64).clamp(0.0, 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cluster_embeddings_separates_speakers() {
        // Single segment
        let single = vec![SegmentEmbedding {
            start: 0.0,
            end: 1.0,
            embedding: vec![1.0, 0.0],
        }];
        assert_eq!(cluster_embeddings(&single, 0.7), vec![0]);

        // Four segments: two clusters
        let segments = vec![
            SegmentEmbedding {
                start: 0.0,
                end: 1.0,
                embedding: vec![1.0, 0.0, 0.0],
            },
            SegmentEmbedding {
                start: 1.0,
                end: 2.0,
                embedding: vec![0.95, 0.05, 0.0],
            },
            SegmentEmbedding {
                start: 2.0,
                end: 3.0,
                embedding: vec![0.0, 1.0, 0.0],
            },
            SegmentEmbedding {
                start: 3.0,
                end: 4.0,
                embedding: vec![0.0, 0.95, 0.05],
            },
        ];

        let labels = cluster_embeddings(&segments, 0.7);
        assert_eq!(labels.len(), 4);
        assert_eq!(labels[0], labels[1]);
        assert_eq!(labels[2], labels[3]);
        assert_ne!(labels[0], labels[2]);
    }

    #[test]
    fn cluster_embeddings_finds_one_speaker_in_one_voice() {
        let segments: Vec<SegmentEmbedding> = [
            [1.0, 0.0, 0.0],
            [0.97, 0.05, 0.0],
            [0.98, 0.0, 0.04],
            [0.96, 0.03, 0.02],
            [0.99, 0.02, 0.01],
        ]
        .iter()
        .enumerate()
        .map(|(i, embedding)| SegmentEmbedding {
            start: i as f64,
            end: (i + 1) as f64,
            embedding: embedding.to_vec(),
        })
        .collect();

        assert_eq!(cluster_embeddings(&segments, 0.7), vec![0; 5]);
    }
}
