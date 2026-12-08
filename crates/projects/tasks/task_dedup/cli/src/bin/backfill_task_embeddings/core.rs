use std::num::NonZeroUsize;

use anyhow::Result;
use futures::StreamExt as _;
use serde::Serialize;

#[cfg(test)]
mod test;

#[derive(Clone, Copy)]
pub(super) struct Selection {
    pub(super) force: bool,
    pub(super) limit: Option<i64>,
}

pub(super) trait ListTasks {
    async fn list_tasks(&self, selection: Selection) -> Result<Vec<String>>;
}

pub(super) trait WriteEmbeddings {
    async fn embed_and_store(&self, document_id: &str) -> Result<(), EmbeddingFailure>;
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EmbeddingFailure {
    LoadTitle,
    LoadBody,
    Generate,
    Store,
}

pub(super) trait ClearVectors {
    async fn clear_vectors(&self) -> Result<()>;
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(super) enum Report {
    DryRun {
        selected: usize,
    },
    Execute {
        selected: usize,
        succeeded: usize,
        failed: usize,
    },
    Clear,
}

pub(super) async fn backfill(
    source: &impl ListTasks,
    destination: Option<&impl WriteEmbeddings>,
    selection: Selection,
    concurrency: NonZeroUsize,
    mut progress: impl FnMut(usize, usize, Result<(), EmbeddingFailure>),
) -> Result<Report> {
    let tasks = source.list_tasks(selection).await?;
    let selected = tasks.len();
    let Some(destination) = destination else {
        return Ok(Report::DryRun { selected });
    };

    let mut results = futures::stream::iter(tasks)
        .map(|id| async move { destination.embed_and_store(&id).await })
        .buffer_unordered(concurrency.get());

    let mut succeeded = 0;
    let mut failed = 0;
    while let Some(result) = results.next().await {
        if result.is_ok() {
            succeeded += 1;
        } else {
            failed += 1;
        }
        progress(succeeded + failed, selected, result);
    }

    Ok(Report::Execute {
        selected,
        succeeded,
        failed,
    })
}

pub(super) async fn clear(destination: &impl ClearVectors) -> Result<Report> {
    destination.clear_vectors().await?;
    Ok(Report::Clear)
}
