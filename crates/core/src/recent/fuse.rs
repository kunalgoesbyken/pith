use super::rank::{Candidate, typed_query};
use crate::FieldSnapshot;

const RRF_K: f32 = 60.0;
const MIN_QUERY_CHARS: usize = 24;

pub(super) fn semantic_query(field: &FieldSnapshot) -> Option<String> {
    let typed = typed_query(field).trim();
    (typed.chars().count() >= MIN_QUERY_CHARS)
        .then(|| format!("{typed} {}", field.window_title).trim().to_string())
}

fn gain(rank: usize) -> f32 {
    1.0 / (RRF_K + rank as f32)
}

pub(super) fn fuse<'a>(
    lexical: Vec<Candidate<'a>>,
    semantic: Vec<Candidate<'a>>,
) -> Vec<Candidate<'a>> {
    if semantic.is_empty() {
        return lexical;
    }
    let mut fused: Vec<Candidate<'a>> = lexical
        .iter()
        .enumerate()
        .map(|(index, candidate)| Candidate {
            score: gain(index + 1),
            ..*candidate
        })
        .collect();
    for (index, candidate) in semantic.into_iter().enumerate() {
        let share = gain(index + 1);
        match fused
            .iter_mut()
            .find(|known| std::ptr::eq(known.snippet, candidate.snippet))
        {
            Some(known) => known.score += share,
            None => fused.push(Candidate {
                score: share,
                ..candidate
            }),
        }
    }
    fused.sort_by(|a, b| b.score.total_cmp(&a.score));
    fused
}
