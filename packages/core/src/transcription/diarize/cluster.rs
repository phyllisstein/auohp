use kodama::{Method, linkage};
use petgraph::unionfind::UnionFind;
use simsimd::SpatialSimilarity;
use std::collections::HashMap;

use super::SegmentEmbedding;

/// Segments shorter than this (seconds) don't get a vote in forming clusters:
/// a speaker embedding pools statistics over its segment's frames, and below
/// 1.5 s those describe the syllable more than the voice, so the embedding sits
/// about as far from its own speaker as from anyone else.
const MIN_CLUSTER_DURATION: f64 = 1.5;

/// Cluster speaker embeddings using hierarchical agglomerative clustering.
///
/// Returns a Vec of speaker IDs (0-indexed), one per input segment. Segments
/// of at least [`MIN_CLUSTER_DURATION`] form the clusters, which merge only
/// while their average-linkage cosine distance is below `merge_threshold`, so
/// the speaker count falls out of the audio rather than being fixed in
/// advance. Shorter segments then join the cluster with the nearest centroid.
pub fn cluster_embeddings(
    segment_embeddings: &[SegmentEmbedding],
    merge_threshold: f64,
) -> Vec<usize> {
    let (long, short): (Vec<usize>, Vec<usize>) = (0..segment_embeddings.len())
        .partition(|&i| segment_embeddings[i].end - segment_embeddings[i].start >= MIN_CLUSTER_DURATION);
    tracing::debug!(long = long.len(), short = short.len(), "clustering partition");

    // Too few long segments to cluster on: let everything vote.
    if long.len() < 2 {
        let all: Vec<&[f32]> = segment_embeddings.iter().map(|s| s.embedding.as_slice()).collect();
        return linkage_labels(&all, merge_threshold);
    }

    let long_embeddings: Vec<&[f32]> = long
        .iter()
        .map(|&i| segment_embeddings[i].embedding.as_slice())
        .collect();
    let long_labels = linkage_labels(&long_embeddings, merge_threshold);

    // Sum unit vectors, so a cluster's direction isn't dominated by whichever
    // members happen to have large norms. Cosine distance ignores the sum's
    // magnitude, so there's no need to divide by the count.
    let n_clusters = long_labels.iter().max().map_or(0, |&l| l + 1);
    let dim = long_embeddings[0].len();
    let mut centroids = vec![vec![0.0f32; dim]; n_clusters];
    for (embedding, &label) in long_embeddings.iter().zip(&long_labels) {
        let norm = embedding.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::EPSILON);
        for (c, x) in centroids[label].iter_mut().zip(embedding.iter()) {
            *c += x / norm;
        }
    }

    let mut labels = vec![0usize; segment_embeddings.len()];
    for (&i, &label) in long.iter().zip(&long_labels) {
        labels[i] = label;
    }
    for &i in &short {
        labels[i] = centroids
            .iter()
            .map(|centroid| cosine_distance(&segment_embeddings[i].embedding, centroid))
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(0, |(label, _)| label);
    }
    labels
}

/// Average-linkage hierarchical agglomerative clustering over `embeddings`, cut
/// at `merge_threshold`. Labels are 0-indexed in order of first appearance.
fn linkage_labels(embeddings: &[&[f32]], merge_threshold: f64) -> Vec<usize> {
    let n = embeddings.len();
    if n == 1 {
        return vec![0];
    }

    let mut condensed: Vec<f64> = Vec::with_capacity(n * (n - 1) / 2);
    for i in 0..n - 1 {
        for j in i + 1..n {
            condensed.push(cosine_distance(embeddings[i], embeddings[j]));
        }
    }

    let dendrogram = linkage(&mut condensed, n, Method::Average);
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

    // Average linkage is monotone (merge heights never decrease), so every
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

    #[test]
    fn short_segments_join_nearest_cluster_without_voting() {
        let segment = |start: f64, end: f64, embedding: [f32; 3]| SegmentEmbedding {
            start,
            end,
            embedding: embedding.to_vec(),
        };
        let segments = vec![
            segment(0.0, 2.0, [1.0, 0.0, 0.0]),
            segment(2.0, 4.0, [0.95, 0.05, 0.0]),
            segment(4.0, 6.0, [0.0, 1.0, 0.0]),
            segment(6.0, 8.0, [0.0, 0.95, 0.05]),
            // Short and off-axis: as its own cluster it would add a third
            // speaker at 0.7; assigned, it joins the nearer voice.
            segment(8.0, 8.5, [0.25, 0.1, 0.96]),
        ];

        let labels = cluster_embeddings(&segments, 0.7);
        assert_eq!(labels[0], labels[1]);
        assert_eq!(labels[2], labels[3]);
        assert_ne!(labels[0], labels[2]);
        assert_eq!(labels[4], labels[0]);
    }
}
