//! Outbound adapter for initializing markdown content through lexical-service and sync-service.

/// Canonical blank-markdown Loro "golden" snapshot.
const MARKDOWN_GOLDEN_SNAPSHOT: &[u8] =
    include_bytes!("../../../../../static_assets/markdown-golden.1.bin");

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use lexical_client::LexicalClient;
use lexical_client::notion::{
    NotionSnapshotLinks, NotionSnapshotPage, NotionSnapshotRequest, NotionSnapshotUser,
};
use lexical_client::parse_markdown::MarkdownSnapshotOptions;
use sync_service_client::{SyncServiceClient, initialize::SnapshotAlreadyExists};
use tokio_retry::{RetryIf, strategy::FixedInterval};

use documents_core::models::DocumentError;
use documents_core::notion_markdown::NotionMarkdown;
use documents_core::ports::markdown::{
    LexicalSnapshotPort, MarkdownInitializationOptions, MarkdownInitializationPort,
    MarkdownSnapshot, SyncInitializeSnapshotPort,
};

impl LexicalSnapshotPort for crate::clients::LexicalDocuments {
    async fn markdown_to_loro_snapshot(
        &self,
        markdown: &str,
        options: MarkdownInitializationOptions,
    ) -> anyhow::Result<Vec<u8>> {
        LexicalClient::markdown_to_loro_snapshot(
            self,
            markdown,
            MarkdownSnapshotOptions {
                initial_pins: options.initial_pins,
            },
        )
        .await
    }

    async fn notion_to_loro_snapshot(
        &self,
        notion: &NotionMarkdown,
    ) -> anyhow::Result<MarkdownSnapshot> {
        let request = NotionSnapshotRequest {
            markdown: &notion.markdown,
            links: NotionSnapshotLinks {
                databases: notion
                    .databases
                    .iter()
                    .map(|occurrence| {
                        use documents_core::notion_markdown::{
                            NotionDatabaseFallback as Reason, NotionDatabaseTarget as Source,
                        };
                        use lexical_client::notion::{
                            NotionSnapshotDatabaseFallback as Fallback,
                            NotionSnapshotDatabaseOccurrence,
                            NotionSnapshotDatabaseTarget as Target,
                        };
                        let target = match &occurrence.target {
                            Source::Resolved {
                                database_id,
                                table_id,
                                view_id,
                            } => Target::Resolved {
                                database_id: database_id.to_string(),
                                table_id: table_id.to_string(),
                                view_id: view_id.map(|id| id.to_string()),
                            },
                            Source::Fallback { reason } => Target::Fallback {
                                reason: match reason {
                                    Reason::NoAccess => Fallback::NoAccess,
                                    Reason::NotFound => Fallback::NotFound,
                                    Reason::NotImported => Fallback::NotImported,
                                    Reason::Unresolved => Fallback::Unresolved,
                                },
                            },
                        };
                        NotionSnapshotDatabaseOccurrence {
                            container_id: occurrence.container_id.clone(),
                            ordinal: occurrence.ordinal,
                            target,
                        }
                    })
                    .collect(),
                pages: notion
                    .pages
                    .iter()
                    .map(|(notion_id, page)| {
                        let page = NotionSnapshotPage {
                            document_id: page.document_id.to_string(),
                            name: page.name.clone(),
                        };
                        (notion_id.clone(), page)
                    })
                    .collect(),
                users: notion
                    .users
                    .iter()
                    .map(|(notion_id, user)| {
                        let user = NotionSnapshotUser {
                            user_id: user.user_id.clone(),
                            email: user.email.clone(),
                        };
                        (notion_id.clone(), user)
                    })
                    .collect(),
            },
        };
        let converted = LexicalClient::notion_to_loro_snapshot(self, &request).await?;
        Ok(MarkdownSnapshot {
            snapshot: converted.snapshot,
            markdown: converted.markdown,
        })
    }
}

impl SyncInitializeSnapshotPort for crate::clients::SyncServiceDocuments {
    fn initialize_from_snapshot(
        &self,
        document_id: &str,
        snapshot: &[u8],
    ) -> impl Future<Output = anyhow::Result<()>> + Send {
        SyncServiceClient::initialize_from_snapshot(self, document_id, snapshot)
    }
}

/// When the sync-service snapshot write finishes relative to the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyncInitialization {
    /// Return only after sync-service holds the snapshot.
    Awaited,
    /// Return immediately and write the snapshot in a background task. Only
    /// sound in a long-lived process: a Lambda freezes, and a CLI exits, with
    /// the task still pending, leaving a document that never loads.
    Detached,
}

/// Markdown initializer backed by lexical-service and sync-service clients.
///
/// Generic over the two port traits so tests can substitute mocks; defaults
/// preserve the production wiring with the real HTTP clients.
#[derive(Clone)]
pub struct LexicalSyncMarkdownInitializer<
    L = crate::clients::LexicalDocuments,
    S = crate::clients::SyncServiceDocuments,
> {
    lexical_client: L,
    sync_service_client: Arc<S>,
    sync_initialization: SyncInitialization,
}

impl<L, S> LexicalSyncMarkdownInitializer<L, S> {
    /// Construct an initializer that returns once sync-service holds the snapshot.
    pub fn new(lexical_client: L, sync_service_client: S) -> Self {
        Self {
            lexical_client,
            sync_service_client: Arc::new(sync_service_client),
            sync_initialization: SyncInitialization::Awaited,
        }
    }

    /// Construct an initializer that writes the snapshot in a background task,
    /// so optimistic document creation can return before sync-service does.
    /// Only for long-lived servers.
    pub fn detached(lexical_client: L, sync_service_client: S) -> Self {
        Self {
            sync_initialization: SyncInitialization::Detached,
            ..Self::new(lexical_client, sync_service_client)
        }
    }
}

impl<L, S> MarkdownInitializationPort for LexicalSyncMarkdownInitializer<L, S>
where
    L: LexicalSnapshotPort,
    S: SyncInitializeSnapshotPort + 'static,
{
    #[tracing::instrument(skip(self, markdown), err)]
    async fn initialize_existing_markdown(
        &self,
        document_id: &str,
        markdown: &str,
        options: MarkdownInitializationOptions,
    ) -> Result<Vec<u8>, DocumentError> {
        let await_persistence = options.await_persistence;
        let loro_snapshot: Vec<u8> = if markdown.is_empty() && options.initial_pins.is_none() {
            MARKDOWN_GOLDEN_SNAPSHOT.into()
        } else {
            self.lexical_client
                .markdown_to_loro_snapshot(markdown, options)
                .await
                .map_err(DocumentError::Internal)?
        };

        if await_persistence {
            initialize_with_retry(&*self.sync_service_client, document_id, &loro_snapshot)
                .await
                .map_err(DocumentError::Internal)?;
        } else {
            self.initialize_sync(document_id, &loro_snapshot).await?;
        }
        Ok(loro_snapshot)
    }

    #[tracing::instrument(skip(self, notion), fields(markdown_bytes = notion.markdown.len()), err)]
    async fn initialize_existing_notion(
        &self,
        document_id: &str,
        notion: &NotionMarkdown,
        options: MarkdownInitializationOptions,
    ) -> Result<MarkdownSnapshot, DocumentError> {
        let converted = self
            .lexical_client
            .notion_to_loro_snapshot(notion)
            .await
            .map_err(DocumentError::Internal)?;
        if options.await_persistence {
            initialize_with_retry(&*self.sync_service_client, document_id, &converted.snapshot)
                .await
                .map_err(DocumentError::Internal)?;
        } else {
            self.initialize_sync(document_id, &converted.snapshot)
                .await?;
        }
        Ok(converted)
    }
}

impl<L, S> LexicalSyncMarkdownInitializer<L, S>
where
    S: SyncInitializeSnapshotPort + 'static,
{
    /// Hand `loro_snapshot` to sync-service, awaited or detached.
    async fn initialize_sync(
        &self,
        document_id: &str,
        loro_snapshot: &[u8],
    ) -> Result<(), DocumentError> {
        match self.sync_initialization {
            SyncInitialization::Awaited => {
                initialize_with_retry(&*self.sync_service_client, document_id, loro_snapshot)
                    .await
                    .map_err(DocumentError::Internal)?;
            }
            SyncInitialization::Detached => {
                let sync_service_client = Arc::clone(&self.sync_service_client);
                let document_id = document_id.to_owned();
                let snapshot = loro_snapshot.to_vec();
                tokio::spawn(agent_attribution::context::capture(async move {
                    if let Err(error) =
                        initialize_with_retry(&*sync_service_client, &document_id, &snapshot).await
                    {
                        tracing::error!(error=?error, %document_id, "failed to initialize sync service from snapshot");
                    }
                }));
            }
        }

        Ok(())
    }
}

/// POST the snapshot to sync-service, retrying transient failures. A 409 is
/// returned as-is: retrying cannot change it, and callers decide whether an
/// existing snapshot is acceptable.
async fn initialize_with_retry<S: SyncInitializeSnapshotPort>(
    sync_service_client: &S,
    document_id: &str,
    snapshot: &[u8],
) -> anyhow::Result<()> {
    const MAX_ATTEMPTS: usize = 3;
    const RETRY_DELAY: Duration = Duration::from_secs(1);

    let mut attempt = 0usize;
    RetryIf::start(
        FixedInterval::new(RETRY_DELAY).take(MAX_ATTEMPTS - 1),
        || {
            attempt += 1;
            async move {
                let result = sync_service_client
                    .initialize_from_snapshot(document_id, snapshot)
                    .await;
                if let Err(error) = &result
                    && attempt < MAX_ATTEMPTS
                    && !is_snapshot_already_exists(error)
                {
                    tracing::warn!(error=?error, attempt, "failed to initialize sync service from snapshot, retrying in 1s");
                }
                result
            }
        },
        |error: &anyhow::Error| !is_snapshot_already_exists(error),
    )
    .await
}

fn is_snapshot_already_exists(error: &anyhow::Error) -> bool {
    error.is::<SnapshotAlreadyExists>()
}

#[cfg(test)]
mod tests {
    use super::*;
    mockall::mock! {
        pub LexicalSnapshotPort {}
        impl documents_core::ports::markdown::LexicalSnapshotPort for LexicalSnapshotPort {
            fn markdown_to_loro_snapshot(
                &self,
                markdown: &str,
                options: MarkdownInitializationOptions,
            ) -> impl Future<Output = anyhow::Result<Vec<u8>>> + Send;

            fn notion_to_loro_snapshot(
                &self,
                notion: &NotionMarkdown,
            ) -> impl Future<Output = anyhow::Result<MarkdownSnapshot>> + Send;
        }
    }

    mockall::mock! {
        pub SyncInitializeSnapshotPort {}
        impl documents_core::ports::markdown::SyncInitializeSnapshotPort for SyncInitializeSnapshotPort {
            fn initialize_from_snapshot(
                &self,
                document_id: &str,
                snapshot: &[u8],
            ) -> impl Future<Output = anyhow::Result<()>> + Send;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_awaited_initializer_fails_when_sync_service_never_takes_the_snapshot() {
        let mut lexical = MockLexicalSnapshotPort::new();
        lexical
            .expect_markdown_to_loro_snapshot()
            .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
        let mut sync = MockSyncInitializeSnapshotPort::new();
        sync.expect_initialize_from_snapshot()
            .returning(|_, _| Box::pin(async { Err(anyhow::anyhow!("sync-service unavailable")) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let initialized = initializer
            .initialize_existing_markdown(
                "doc1",
                "# Launch plan",
                MarkdownInitializationOptions::default(),
            )
            .await;

        assert!(initialized.is_err());
    }

    #[tokio::test]
    async fn empty_markdown_skips_lexical_and_fires_sync_with_golden() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();

        lexical.expect_markdown_to_loro_snapshot().times(0);
        sync.expect_initialize_from_snapshot()
            .withf(|id, bytes| id == "doc1" && bytes == MARKDOWN_GOLDEN_SNAPSHOT)
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let snapshot = initializer
            .initialize_existing_markdown("doc1", "", MarkdownInitializationOptions::default())
            .await
            .unwrap();
        assert_eq!(snapshot, MARKDOWN_GOLDEN_SNAPSHOT);
    }

    #[tokio::test]
    async fn empty_markdown_with_pins_uses_lexical_canonical_snapshot() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();
        lexical
            .expect_markdown_to_loro_snapshot()
            .withf(|markdown, pins| {
                markdown.is_empty() && pins.initial_pins == Some(vec!["field".to_string()])
            })
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![4, 2]) }));
        sync.expect_initialize_from_snapshot()
            .withf(|id, snapshot| id == "task" && snapshot == [4, 2])
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let pins = vec!["field".to_string()];
        assert_eq!(
            initializer
                .initialize_existing_markdown(
                    "task",
                    "",
                    MarkdownInitializationOptions {
                        initial_pins: Some(pins),
                        ..Default::default()
                    }
                )
                .await
                .unwrap(),
            [4, 2]
        );
    }

    #[tokio::test]
    async fn empty_markdown_with_explicit_empty_pins_uses_lexical() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();
        lexical
            .expect_markdown_to_loro_snapshot()
            .withf(|markdown, options| markdown.is_empty() && options.initial_pins == Some(vec![]))
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![4, 3]) }));
        sync.expect_initialize_from_snapshot()
            .withf(|id, snapshot| id == "task" && snapshot == [4, 3])
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let snapshot = initializer
            .initialize_existing_markdown(
                "task",
                "",
                MarkdownInitializationOptions {
                    initial_pins: Some(vec![]),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(snapshot, [4, 3]);
    }

    #[tokio::test]
    async fn durable_initialization_waits_even_with_a_detached_default() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();
        let (started, observed) = tokio::sync::oneshot::channel();
        let (finish, finished) = tokio::sync::oneshot::channel();
        lexical
            .expect_markdown_to_loro_snapshot()
            .returning(|_, _| Box::pin(async { Ok(vec![1]) }));
        sync.expect_initialize_from_snapshot()
            .times(1)
            .return_once(|_, _| {
                Box::pin(async move {
                    started.send(()).unwrap();
                    finished.await.unwrap();
                    Ok(())
                })
            });
        let initializer = LexicalSyncMarkdownInitializer::detached(lexical, sync);
        let task = tokio::spawn(async move {
            initializer
                .initialize_existing_markdown(
                    "task",
                    "",
                    MarkdownInitializationOptions {
                        await_persistence: true,
                        ..Default::default()
                    },
                )
                .await
        });
        observed.await.unwrap();
        assert!(
            !task.is_finished(),
            "creation acknowledged before snapshot persistence"
        );
        finish.send(()).unwrap();
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn notion_task_initialization_waits_even_with_a_detached_default() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();
        let (started, observed) = tokio::sync::oneshot::channel();
        let (finish, finished) = tokio::sync::oneshot::channel();
        lexical.expect_notion_to_loro_snapshot().returning(|_| {
            Box::pin(async {
                Ok(MarkdownSnapshot {
                    snapshot: vec![1],
                    markdown: "Body".into(),
                })
            })
        });
        sync.expect_initialize_from_snapshot()
            .times(1)
            .return_once(|_, _| {
                Box::pin(async move {
                    started.send(()).unwrap();
                    finished.await.unwrap();
                    Ok(())
                })
            });
        let initializer = LexicalSyncMarkdownInitializer::detached(lexical, sync);
        let task = tokio::spawn(async move {
            initializer
                .initialize_existing_notion(
                    "task",
                    &NotionMarkdown::default(),
                    MarkdownInitializationOptions {
                        await_persistence: true,
                        ..Default::default()
                    },
                )
                .await
        });
        observed.await.unwrap();
        assert!(!task.is_finished());
        finish.send(()).unwrap();
        task.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn non_empty_markdown_calls_lexical_then_sync() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();

        lexical
            .expect_markdown_to_loro_snapshot()
            .withf(|m, pins| m == "# hi" && pins.initial_pins.is_none())
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
        sync.expect_initialize_from_snapshot()
            .withf(|id, bytes| id == "doc2" && bytes == [1, 2, 3])
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(()) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let snapshot = initializer
            .initialize_existing_markdown("doc2", "# hi", MarkdownInitializationOptions::default())
            .await
            .unwrap();
        assert_eq!(snapshot, [1, 2, 3]);
    }

    #[tokio::test(start_paused = true)]
    async fn awaited_returns_sync_failure_after_retrying() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();

        lexical
            .expect_markdown_to_loro_snapshot()
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
        sync.expect_initialize_from_snapshot()
            .times(3)
            .returning(|_, _| Box::pin(async { Err(anyhow::anyhow!("sync-service unavailable")) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let error = initializer
            .initialize_existing_markdown("doc3", "# hi", MarkdownInitializationOptions::default())
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "sync-service unavailable");
    }

    #[tokio::test(start_paused = true)]
    async fn awaited_does_not_retry_an_existing_snapshot() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();

        lexical
            .expect_markdown_to_loro_snapshot()
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
        sync.expect_initialize_from_snapshot()
            .times(1)
            .returning(|_, _| Box::pin(async { Err(SnapshotAlreadyExists.into()) }));

        let initializer = LexicalSyncMarkdownInitializer::new(lexical, sync);
        let error = initializer
            .initialize_existing_markdown("doc4", "# hi", MarkdownInitializationOptions::default())
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "snapshot already exists");
    }

    #[tokio::test(start_paused = true)]
    async fn detached_returns_the_snapshot_without_waiting_for_sync() {
        let mut lexical = MockLexicalSnapshotPort::new();
        let mut sync = MockSyncInitializeSnapshotPort::new();

        lexical
            .expect_markdown_to_loro_snapshot()
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(vec![1, 2, 3]) }));
        sync.expect_initialize_from_snapshot()
            .returning(|_, _| Box::pin(async { Err(anyhow::anyhow!("sync-service unavailable")) }));

        let initializer = LexicalSyncMarkdownInitializer::detached(lexical, sync);
        let snapshot = initializer
            .initialize_existing_markdown("doc5", "# hi", MarkdownInitializationOptions::default())
            .await
            .unwrap();
        assert_eq!(snapshot, [1, 2, 3]);
    }
}
