use super::*;
use serde_json::json;

const QUERY: &str = include_str!("hydration_search_changes.graphql");

/// Deterministic xorshift, so a failure names its seed.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn item(rng: &mut Rng) -> Json {
    if rng.below(5) == 0 {
        return json!({
            "__typename": "GraphqlSoupEmailThread", "id": format!("thread-{}", rng.below(3)),
            "name": (["Re: plan", "Weekly", "Invoice"][rng.below(3) as usize]),
        });
    }
    let mut item = serde_json::Map::new();
    item.insert("__typename".into(), json!("GraphqlSoupDocument"));
    item.insert("id".into(), json!(format!("doc-{}", rng.below(8))));
    if rng.below(3) != 0 {
        item.insert(
            "name".into(),
            json!(["Plan", "Notes", "Task"][rng.below(3) as usize]),
        );
    }
    if rng.below(2) == 0 {
        item.insert(
            "fileType".into(),
            json!(["md", "pdf"][rng.below(2) as usize]),
        );
    }
    if rng.below(2) == 0 {
        item.insert(
            "ownerId".into(),
            json!(["viewer", "other"][rng.below(2) as usize]),
        );
    }
    if rng.below(3) == 0 {
        item.insert("properties".into(), json!([]));
    }
    Json::Object(item)
}

fn response(rng: &mut Rng) -> Json {
    let items: Vec<Json> = (0..=rng.below(4)).map(|_| item(rng)).collect();
    json!({"user": {"id": "viewer", "soup": {"items": items}}})
}

static NO_VARIABLES: std::sync::LazyLock<serde_json::Map<String, Json>> =
    std::sync::LazyLock::new(serde_json::Map::new);

fn write<'a>(data: &'a Json, identity: Option<&'a str>) -> NetworkWrite<'a> {
    NetworkWrite {
        query: QUERY,
        operation_name: None,
        variables: &NO_VARIABLES,
        data,
        identity,
        channel: None,
    }
}

fn normalized(
    engine: &mut Engine<InMemoryStorage>,
    op: Option<OpId>,
    write: NetworkWrite<'_>,
) -> NormalizedResponse {
    engine
        .normalize_network(
            op.map(|op_id| QueryRegistration {
                op_id,
                entity_resolvers: &[],
            }),
            write,
        )
        .unwrap()
}

/// A staged write, with reads run between its two halves, writes what the
/// whole write writes, reports what it reports, and registers its query as
/// it does: later writes report the same operations on both sides.
#[test]
fn a_staged_write_commits_as_the_whole_write() {
    pollster::block_on(async {
        let variables = serde_json::Map::new();
        let mut staged_count = 0;
        for seed in 1..=40u64 {
            let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let mut whole = Engine::new(InMemoryStorage::new());
            let mut steps = Engine::new(InMemoryStorage::new());
            let mut keys = BTreeSet::new();
            for step in 0..30u64 {
                let data = response(&mut rng);
                let identity = (rng.below(4) != 0).then_some("viewer");
                let registration = (rng.below(3) != 0).then(|| rng.below(5));
                let origin = registration.or_else(|| (rng.below(2) == 0).then(|| rng.below(5)));
                if rng.below(2) == 0 {
                    let op = rng.below(5);
                    for engine in [&mut whole, &mut steps] {
                        engine
                            .read_query(Some(op), QUERY, None, &variables)
                            .await
                            .unwrap();
                    }
                }
                let input = write(&data, identity);
                // The staged side reads between its halves, so before its
                // write here, registering an operation the write may change.
                whole
                    .read_query(Some(100 + step), QUERY, None, &variables)
                    .await
                    .unwrap();
                let response = normalized(&mut whole, registration, input);
                let expected = whole
                    .write_normalized_query(origin, input, response, Vec::new())
                    .await
                    .unwrap();
                let mut response = Some(normalized(&mut steps, registration, input));
                let actual = match steps.stage_write(input, &mut response, &[]).await.unwrap() {
                    Some(staged) => {
                        staged_count += 1;
                        assert!(response.is_none(), "staging takes the response");
                        steps
                            .read_query(Some(100 + step), QUERY, None, &variables)
                            .await
                            .unwrap();
                        assert!(
                            steps.staged_write_current(&staged),
                            "seed {seed} step {step}"
                        );
                        steps
                            .commit_staged_write(staged, origin, Vec::new())
                            .await
                            .unwrap()
                    }
                    None => {
                        steps
                            .read_query(Some(100 + step), QUERY, None, &variables)
                            .await
                            .unwrap();
                        steps
                            .write_normalized_query(
                                origin,
                                input,
                                response.expect("an unstaged write keeps its response"),
                                Vec::new(),
                            )
                            .await
                            .unwrap()
                    }
                };
                assert_eq!(
                    format!("{actual:?}"),
                    format!("{expected:?}"),
                    "seed {seed} step {step}"
                );
                keys.extend(expected.changed.iter().cloned());
                let keys: Vec<_> = keys.iter().cloned().collect();
                assert_eq!(
                    steps.storage().get_batch(&keys).await.unwrap(),
                    whole.storage().get_batch(&keys).await.unwrap(),
                    "seed {seed} step {step}"
                );
            }
        }
        assert!(staged_count > 800, "only {staged_count} writes staged");
    });
}

/// Another write between the halves makes the staged write stale, so the
/// host runs the write whole instead.
#[test]
fn a_write_between_the_halves_makes_a_staged_write_stale() {
    pollster::block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let first = json!({"user": {"id": "viewer", "soup": {"items": [
            {"__typename": "GraphqlSoupDocument", "id": "doc", "name": "Plan"}
        ]}}});
        let input = write(&first, Some("viewer"));
        let response = normalized(&mut engine, None, input);
        engine
            .write_normalized_query(None, input, response, Vec::new())
            .await
            .unwrap();
        let second = json!({"user": {"id": "viewer", "soup": {"items": [
            {"__typename": "GraphqlSoupDocument", "id": "doc", "name": "Notes"}
        ]}}});
        let input = write(&second, Some("viewer"));
        let mut response = Some(normalized(&mut engine, Some(1), input));
        let staged = engine
            .stage_write(input, &mut response, &[])
            .await
            .unwrap()
            .expect("stageable");
        assert!(engine.staged_write_current(&staged));
        let third = json!({"user": {"id": "viewer", "soup": {"items": [
            {"__typename": "GraphqlSoupDocument", "id": "doc", "name": "Task"}
        ]}}});
        let variables = serde_json::Map::new();
        engine
            .hydrate_query(QUERY, None, &variables, &third, Some("viewer"))
            .await
            .unwrap();
        assert!(!engine.staged_write_current(&staged));
        let schema = engine.schema_snapshot();
        let input = write(&second, Some("viewer"));
        let mut response = Some(normalized(&mut engine, None, input));
        let staged = engine
            .stage_write(input, &mut response, &[])
            .await
            .unwrap()
            .expect("stageable");
        engine.install_schema(&schema).unwrap();
        assert!(!engine.staged_write_current(&staged));
    });
}

/// A write that binds or switches the account, a mutation's answer, a
/// response normalized under another schema, and one that composes with
/// optimistic layers all run whole.
#[test]
fn writes_the_whole_write_handles_differently_are_not_staged() {
    pollster::block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let data = json!({"user": {"id": "viewer", "soup": {"items": []}}});
        let input = write(&data, Some("viewer"));
        let mut response = Some(normalized(&mut engine, None, input));
        assert!(
            engine
                .stage_write(input, &mut response, &[])
                .await
                .unwrap()
                .is_none(),
            "binds the account"
        );
        engine
            .write_normalized_query(None, input, response.take().unwrap(), Vec::new())
            .await
            .unwrap();
        let other = write(&data, Some("someone-else"));
        let mut response = Some(normalized(&mut engine, None, other));
        assert!(
            engine
                .stage_write(other, &mut response, &[])
                .await
                .unwrap()
                .is_none(),
            "switches the account"
        );
        assert!(response.is_some(), "an unstaged write keeps its response");

        let mut response = Some(normalized(&mut engine, None, input));
        let schema = engine.schema_snapshot();
        engine.install_schema(&schema).unwrap();
        assert!(
            engine
                .stage_write(input, &mut response, &[])
                .await
                .unwrap()
                .is_none(),
            "normalized under another schema"
        );

        let mutation = json!({"setEntityProperty": {"id": "property"}});
        let variables = serde_json::Map::new();
        let answer = NetworkWrite {
            query: "mutation { setEntityProperty { id } }",
            operation_name: None,
            variables: &variables,
            data: &mutation,
            identity: None,
            channel: None,
        };
        let mut response = Some(engine.normalize_network(None, answer).unwrap());
        assert!(
            engine
                .stage_write(answer, &mut response, &[])
                .await
                .unwrap()
                .is_none(),
            "a mutation's answer"
        );
    });
}
