//! Incremental ranking of streamed storage rows and optimistic projections.
//! Only winners are cloned; the heap owns at most limit + 1 documents.

use super::{
    SearchCursor, SearchDocument, SearchDocumentRef, SearchPage, SearchQuery, SearchRequest,
    compare_recent_rows, score_normalized_query,
};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

struct Scored {
    document: SearchDocument,
    score: f64,
}

impl Ord for Scored {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(
            self.document.as_borrowed(),
            self.score,
            other.document.as_borrowed(),
            other.score,
        )
    }
}
impl PartialOrd for Scored {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl PartialEq for Scored {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Scored {}

fn compare(
    left: SearchDocumentRef<'_>,
    left_score: f64,
    right: SearchDocumentRef<'_>,
    right_score: f64,
) -> Ordering {
    // Better results are smaller, so the heap keeps its worst result at the root.
    right_score
        .total_cmp(&left_score)
        .then_with(|| compare_recent_rows(left, right))
}

pub(crate) struct SearchRanker<'a> {
    request: &'a SearchRequest,
    query: &'a SearchQuery,
    best: BinaryHeap<Scored>,
}

impl<'a> SearchRanker<'a> {
    pub(crate) fn new(request: &'a SearchRequest, query: &'a SearchQuery) -> Self {
        Self {
            request,
            query,
            best: BinaryHeap::with_capacity(request.limit + 1),
        }
    }

    pub(crate) fn push(&mut self, document: SearchDocumentRef<'_>) {
        let score = if self.query.is_empty() {
            Some(0.0)
        } else {
            score_normalized_query(document, self.query, self.request.now_ms)
        };
        let Some(score) = score else { return };
        if self.best.len() < self.request.limit + 1 {
            self.best.push(Scored {
                document: document.into_owned(),
                score,
            });
        } else if let Some(mut worst) = self.best.peek_mut()
            && compare(document, score, worst.document.as_borrowed(), worst.score).is_lt()
        {
            *worst = Scored {
                document: document.into_owned(),
                score,
            };
        }
    }

    pub(crate) fn finish(self, scanned_rows: usize) -> SearchPage {
        let has_more = self.best.len() > self.request.limit;
        let documents: Vec<_> = self
            .best
            .into_sorted_vec()
            .into_iter()
            .take(self.request.limit)
            .map(|hit| hit.document)
            .collect();
        let next_cursor = documents
            .last()
            .filter(|_| self.query.is_empty() && has_more)
            .map(|last| SearchCursor {
                timestamp_ms: last.timestamp_ms,
                record_key: last.record_key.clone(),
            });
        SearchPage {
            projection_version: super::QUICK_ACCESS_PROJECTION_VERSION,
            documents,
            next_cursor,
            scanned_rows,
        }
    }
}

#[cfg(test)]
mod test;
