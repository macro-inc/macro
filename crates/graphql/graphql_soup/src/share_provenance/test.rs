use std::{collections::HashSet, sync::Mutex};

use super::*;

/// Records each lookup's batch and answers `Direct` for every entity.
#[derive(Clone, Default)]
struct RecordingReader(Arc<Mutex<Vec<Vec<(Uuid, EntityType)>>>>);

#[async_trait]
impl ShareProvenanceReader for RecordingReader {
    async fn get_entities_share_provenance(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, rootcause::Report> {
        self.0.lock().unwrap().push(entities.to_vec());
        Ok(entities
            .iter()
            .map(|&(entity_id, entity_type)| EntityShareProvenance {
                entity_id,
                entity_type,
                kind: ShareProvenanceKind::Direct,
                channel_id: None,
                channel_name: None,
                team_id: None,
                team_name: None,
            })
            .collect())
    }
}

fn viewer() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap()
}

#[tokio::test]
async fn a_page_of_mixed_kinds_is_one_lookup() {
    let reader = RecordingReader::default();
    let loader = share_provenance_loader(viewer(), reader.clone());
    let keys = [
        (Uuid::from_u128(1), EntityType::Document),
        (Uuid::from_u128(2), EntityType::Project),
        (Uuid::from_u128(3), EntityType::Database),
        (Uuid::from_u128(4), EntityType::Form),
    ];

    let loaded = futures::future::join_all(keys.iter().map(|key| loader.load_one(*key))).await;

    assert!(loaded.iter().all(|value| matches!(value, Ok(Some(_)))));
    let batches = reader.0.lock().unwrap();
    assert_eq!(batches.len(), 1);
    assert_eq!(
        batches[0].iter().copied().collect::<HashSet<_>>(),
        keys.into_iter().collect::<HashSet<_>>()
    );
}

#[tokio::test]
async fn a_page_over_the_lookup_limit_is_split_at_it() {
    let reader = RecordingReader::default();
    let loader = share_provenance_loader(viewer(), reader.clone());
    let keys: Vec<_> = (0..=MAX_SHARE_PROVENANCE_ENTITIES as u128)
        .map(|id| (Uuid::from_u128(id), EntityType::Document))
        .collect();

    loader.load_many(keys).await.unwrap();

    let sizes: Vec<_> = reader.0.lock().unwrap().iter().map(Vec::len).collect();
    assert!(
        sizes
            .iter()
            .all(|size| *size <= MAX_SHARE_PROVENANCE_ENTITIES)
    );
    assert_eq!(
        sizes.iter().sum::<usize>(),
        MAX_SHARE_PROVENANCE_ENTITIES + 1
    );
}

#[test]
fn provenance_converts_to_its_graphql_shape() {
    let channel = Uuid::from_u128(7);
    let value = GraphqlShareProvenance::from(EntityShareProvenance {
        entity_id: Uuid::from_u128(1),
        entity_type: EntityType::Document,
        kind: ShareProvenanceKind::Channel,
        channel_id: Some(channel),
        channel_name: Some("planning".into()),
        team_id: None,
        team_name: None,
    });
    assert_eq!(
        value,
        GraphqlShareProvenance {
            kind: GraphqlShareProvenanceKind::Channel,
            channel_id: Some(ID(channel.to_string())),
            channel_name: Some("planning".into()),
            team_id: None,
            team_name: None,
        }
    );
}

/// Counts lookups running at once, yielding inside each so overlaps show.
#[derive(Clone, Default)]
struct ConcurrencyReader {
    running: Arc<std::sync::atomic::AtomicUsize>,
    most: Arc<std::sync::atomic::AtomicUsize>,
    lookups: Arc<std::sync::atomic::AtomicUsize>,
}

#[async_trait]
impl ShareProvenanceReader for ConcurrencyReader {
    async fn get_entities_share_provenance(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _entities: &[(Uuid, EntityType)],
    ) -> Result<Vec<EntityShareProvenance>, rootcause::Report> {
        use std::sync::atomic::Ordering::SeqCst;
        let now = self.running.fetch_add(1, SeqCst) + 1;
        self.most.fetch_max(now, SeqCst);
        self.lookups.fetch_add(1, SeqCst);
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        self.running.fetch_sub(1, SeqCst);
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn batches_of_one_response_look_up_one_at_a_time() {
    use std::sync::atomic::Ordering::SeqCst;
    let reader = ConcurrencyReader::default();
    let loader = share_provenance_loader(viewer(), reader.clone());
    let keys: Vec<_> = (0..(MAX_SHARE_PROVENANCE_ENTITIES as u128) * 3)
        .map(|id| (Uuid::from_u128(id), EntityType::Project))
        .collect();

    futures::future::join_all(keys.iter().map(|key| loader.load_one(*key))).await;

    assert_eq!(reader.lookups.load(SeqCst), 3);
    assert_eq!(reader.most.load(SeqCst), 1);
}

#[tokio::test]
async fn an_abandoned_response_skips_its_queued_lookups() {
    use std::sync::atomic::Ordering::SeqCst;
    let reader = ConcurrencyReader::default();
    let loader = share_provenance_loader(viewer(), reader.clone());
    let keys: Vec<_> = (0..(MAX_SHARE_PROVENANCE_ENTITIES as u128) * 3)
        .map(|id| (Uuid::from_u128(id), EntityType::Project))
        .collect();

    // The client goes away while the first of three batches is looking up.
    let pending = futures::future::join_all(keys.iter().map(|key| loader.load_one(*key)));
    let abandoned = tokio::time::timeout(std::time::Duration::from_millis(2), pending).await;
    assert!(abandoned.is_err());
    drop(loader);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;

    assert_eq!(reader.lookups.load(SeqCst), 1);
}

/// Resolves `shareProvenance` for `count` projects, as a page would.
struct ProvenancePage;

#[async_graphql::Object]
impl ProvenancePage {
    async fn provenance(&self, ctx: &Context<'_>, count: u32) -> async_graphql::Result<usize> {
        let entities: Vec<_> = (0..u128::from(count))
            .map(|id| EntityType::Project.with_entity_string(Uuid::from_u128(id).to_string()))
            .collect();
        let loaded = futures::future::try_join_all(
            entities
                .iter()
                .map(|entity| load_share_provenance(ctx, entity)),
        )
        .await?;
        Ok(loaded.len())
    }
}

#[tokio::test]
async fn each_websocket_operation_owns_its_loader() {
    use futures::StreamExt;
    use std::sync::atomic::Ordering::SeqCst;
    let reader = ConcurrencyReader::default();
    let schema = async_graphql::Schema::build(
        ProvenancePage,
        async_graphql::EmptyMutation,
        async_graphql::EmptySubscription,
    )
    .extension(ShareProvenancePerOperation)
    .finish();
    let mut session = async_graphql::Data::default();
    session.insert(ShareProvenanceSource::new(viewer(), reader.clone()));
    let session = Arc::new(session);

    // The client cancels an operation of three batches during its first
    // lookup; the socket, and its session data, stay open.
    let query = format!(
        "{{ provenance(count: {}) }}",
        MAX_SHARE_PROVENANCE_ENTITIES * 3
    );
    let mut cancelled =
        schema.execute_stream_with_session_data(Request::new(query), session.clone());
    let pending = tokio::time::timeout(std::time::Duration::from_millis(2), cancelled.next()).await;
    assert!(pending.is_err());
    drop(cancelled);
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(
        reader.lookups.load(SeqCst),
        1,
        "the cancelled operation's queued lookups stop"
    );

    // The retry on the same socket does not wait behind them.
    let response = schema
        .execute_stream_with_session_data(Request::new("{ provenance(count: 1) }"), session)
        .next()
        .await
        .unwrap();
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(reader.lookups.load(SeqCst), 2);
}
