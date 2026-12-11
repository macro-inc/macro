//! Real-process tests of a permission-gated run's backstop (audit mode):
//! the keys it records, the calls it reports outside the approved set, the
//! handle its requests name, and the doors it closes.

use super::*;
use std::sync::Mutex;

/// A server answering every request with `{}`, keeping each request's head.
async fn recording_server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let request = read_request(&mut stream).await;
            let head = request
                .split("\r\n\r\n")
                .next()
                .unwrap_or_default()
                .to_owned();
            kept.lock().unwrap().push(head);
            respond(&mut stream, "{}").await;
        }
    });
    (host, seen)
}

/// Every SDK service at `host`, as a session's run.
fn gated_environment(host: &str, session: Option<(uuid::Uuid, uuid::Uuid)>) -> RunEnvironment {
    let hosts = [
        "storage",
        "cognition",
        "agent-harness",
        "properties",
        "search",
        "auth",
    ]
    .into_iter()
    .map(|service| (service.to_owned(), host.to_owned()))
    .collect();
    RunEnvironment {
        token: "fixture-run-token".into(),
        session_id: session.map(|(session, _)| session),
        execution_id: session.map(|(_, execution)| execution),
        endpoints: SdkEndpoints {
            hosts,
            ..SdkEndpoints::default()
        },
        ..RunEnvironment::default()
    }
}

async fn collect_audited(mut handle: ExecutionHandle) -> (Outcome, Option<MethodAudit>) {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(20), handle.events.recv())
            .await
            .unwrap()
            .unwrap();
        if let EventKind::Finished { outcome, audit } = event.kind {
            return (outcome, audit);
        }
    }
}

async fn run_gated(
    service: &ExecutionService,
    source: &str,
    approved: Option<&[&str]>,
    environment: RunEnvironment,
) -> (Outcome, Option<MethodAudit>) {
    collect_audited(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 20_000,
                    module: None,
                    approved_methods: approved
                        .map(|keys| keys.iter().map(|key| (*key).to_owned()).collect()),
                },
                environment,
            )
            .unwrap(),
    )
    .await
}

fn keys(keys: &[&str]) -> std::collections::BTreeSet<String> {
    keys.iter().map(|key| (*key).to_owned()).collect()
}

/// The receiver header on the request whose first line starts `line`.
fn receiver_of(seen: &[String], line: &str) -> Option<String> {
    let request = seen.iter().find(|head| head.starts_with(line))?;
    request.lines().find_map(|header| {
        let (name, value) = header.split_once(':')?;
        name.eq_ignore_ascii_case("x-macro-sdk-receiver")
            .then(|| value.trim().to_owned())
    })
}

const CALLS: &str = r#"
export async function main({ macro }) {
  const task = macro.tasks.byId("task-1");
  const doc = macro.documents.byId("task-1");
  const quiet = (promise) => promise.then(() => true, () => false);
  return {
    data: {
      taskRename: await quiet(task.rename("renamed")),
      docRename: await quiet(doc.rename("renamed again")),
      name: await quiet(task.name()),
      grants: await quiet(task.access.direct()),
    },
  };
}
"#;

/// Namespace calls are keyed by namespace, handle calls by the handle's
/// class (an inherited method per receiver: `Task.rename` and
/// `Document.rename` are one method), lazy fields and sub-objects by
/// receiver; free selectors are recorded but never unapproved; a call
/// outside the approved set is reported and still runs.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_gated_run_records_each_call_by_its_key_and_reports_unapproved_ones() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, seen) = recording_server().await;
    let (outcome, audit) = run_gated(
        &service,
        CALLS,
        Some(&["Task.rename", "Task.access.direct"]),
        gated_environment(&host, None),
    )
    .await;
    let value = match outcome {
        Outcome::Succeeded { value } => value,
        other => panic!("{other:?}"),
    };
    let audit = audit.expect("a gated run has an audit");
    assert_eq!(
        audit.called,
        keys(&[
            "Document.rename",
            "Task.access.direct",
            "Task.name",
            "Task.rename",
            "documents.byId",
            "tasks.byId",
        ]),
        "{value}"
    );
    assert_eq!(audit.unapproved, keys(&["Document.rename", "Task.name"]));
    assert!(!audit.truncated);
    // Calls the SDK makes for the program (a lazy field reading its
    // detail) aren't the program's.
    assert!(!audit.called.iter().any(|key| key.contains("fetch")));

    let seen = seen.lock().unwrap().clone();
    // Out of the set, still sent: audit mode never refuses.
    let renames: Vec<_> = seen
        .iter()
        .filter(|head| head.contains("/documents/task-1"))
        .collect();
    assert!(renames.len() >= 3, "{seen:#?}");
    // Each request names the handle the program called it through.
    let receivers: std::collections::BTreeSet<String> = seen
        .iter()
        .filter_map(|head| {
            head.lines().find_map(|header| {
                let (name, value) = header.split_once(':')?;
                name.eq_ignore_ascii_case("x-macro-sdk-receiver")
                    .then(|| value.trim().to_owned())
            })
        })
        .collect();
    assert_eq!(
        receivers,
        keys(&["Document;id=task-1", "Task;id=task-1"]),
        "{seen:#?}"
    );
    service.shutdown().await;
}

/// The receiver header on the first request whose target contains `path`.
fn receiver_on(seen: &[String], path: &str) -> Option<String> {
    let request = seen.iter().find(|head| {
        head.split(' ')
            .nth(1)
            .is_some_and(|target| target.contains(path))
    })?;
    receiver_of(std::slice::from_ref(request), "")
}

/// Every request a gated program makes on a document names a handle with
/// that document's id, which the backend requires: a version (numbered
/// within its document) through its document, a canvas through its owner,
/// an artifact as itself.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn every_document_request_names_its_documents_handle() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, seen) = recording_server().await;
    let source = r#"
export async function main({ macro }) {
  const quiet = (promise) => promise.then(() => true, () => false);
  await quiet(macro.documents.byId("doc-1").version(3).read());
  await quiet(macro.tasks.byId("task-1").version(4).read());
  await quiet(macro.documents.byId("canvas-1").canvas().scene());
  await quiet(macro.artifacts.byId("artifact-1").rename("renamed"));
  return { data: null };
}
"#;
    let (outcome, _audit) =
        run_gated(&service, source, Some(&[]), gated_environment(&host, None)).await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    let seen = seen.lock().unwrap().clone();
    for (path, receiver) in [
        ("/documents/doc-1/3", "Document;id=doc-1"),
        ("/documents/task-1/4", "Task;id=task-1"),
        ("/documents/canvas-1/canvas/scene", "Document;id=canvas-1"),
        ("/documents/artifact-1", "Artifact;id=artifact-1"),
    ] {
        assert_eq!(
            receiver_on(&seen, path).as_deref(),
            Some(receiver),
            "{path}: {seen:#?}"
        );
    }
    service.shutdown().await;
}

/// A run without an approved set has no backstop: no audit, and its
/// requests name no handle.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn an_ungated_run_has_no_audit_and_names_no_handle() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, seen) = recording_server().await;
    let (outcome, audit) = run_gated(&service, CALLS, None, gated_environment(&host, None)).await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    assert_eq!(audit, None);
    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty());
    assert_eq!(receiver_of(&seen, "PATCH"), None);
    assert!(
        seen.iter()
            .all(|head| !head.to_ascii_lowercase().contains("x-macro-sdk-receiver")),
        "{seen:#?}"
    );
    service.shutdown().await;
}

/// main's session and execution are wrapped too, object-literal
/// sub-objects included (`execution.reviews`), so those aren't unwatched;
/// what is unwatched is only such sub-objects of handles never seen.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn context_sub_objects_are_watched_and_the_rest_are_listed() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _seen) = recording_server().await;
    let source = r#"
export async function main({ macro, execution }) {
  await execution.reviews.list().catch(() => null);
  return { data: null };
}
"#;
    let (outcome, audit) = run_gated(
        &service,
        source,
        Some(&[]),
        gated_environment(&host, Some((uuid::Uuid::now_v7(), uuid::Uuid::now_v7()))),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    let audit = audit.unwrap();
    assert!(
        audit.called.contains("CodeExecution.reviews.list"),
        "{audit:?}"
    );
    assert!(audit.unapproved.contains("CodeExecution.reviews.list"));
    assert!(
        !audit
            .unwatched
            .iter()
            .any(|key| key.starts_with("CodeExecution.") || key.starts_with("AgentSession.")),
        "{audit:?}"
    );
    // A handle's object-literal sub-objects are wrapped as it is built.
    assert!(
        !audit.unwatched.contains("CallRecord.recording.bytes"),
        "{audit:?}"
    );
    service.shutdown().await;
}

/// A literal sub-object of a handle the program builds itself
/// (`call.recording`) is watched from its first call, with no call through
/// the handle before it.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_handles_literal_sub_object_is_watched_from_its_first_call() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _seen) = recording_server().await;
    let source = r#"
export async function main({ macro }) {
  const call = macro.calls.byId('c1');
  await call.recording.bytes().catch(() => null);
  return { data: null };
}
"#;
    let (outcome, audit) = run_gated(
        &service,
        source,
        Some(&["calls.byId"]),
        gated_environment(&host, None),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    let audit = audit.unwrap();
    assert!(
        audit.called.contains("CallRecord.recording.bytes"),
        "{audit:?}"
    );
    assert!(
        audit.unapproved.contains("CallRecord.recording.bytes"),
        "{audit:?}"
    );
    assert!(audit.unwatched.is_empty(), "{audit:?}");
    service.shutdown().await;
}

/// The SDK's own calls are not the program's: a stream's paging, and the
/// selectors the bootstrap uses to make main's context, aren't recorded.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn the_sdks_own_calls_are_not_recorded() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _seen) = recording_server().await;
    let source = r#"
export async function main({ macro }) {
  try {
    for await (const task of macro.tasks.search({ query: "x", maxItems: 3 })) {
      break;
    }
  } catch {}
  return { data: null };
}
"#;
    let (outcome, audit) = run_gated(
        &service,
        source,
        Some(&["tasks.search"]),
        gated_environment(&host, Some((uuid::Uuid::now_v7(), uuid::Uuid::now_v7()))),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    let audit = audit.unwrap();
    assert_eq!(audit.called, keys(&["tasks.search"]), "{audit:?}");
    assert!(audit.unapproved.is_empty());
    service.shutdown().await;
}

/// A gated run can't make code from strings or change the built-in
/// prototypes; SDK errors (which set their own `name`) still work.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn a_gated_run_closes_code_from_strings_and_prototype_changes() {
    let (_root, service) = setup(Limits::default()).await;
    let (host, _seen) = recording_server().await;
    let source = r#"
export async function main({ macro }) {
  const tries = {};
  const attempt = (name, fn) => { try { fn(); tries[name] = "ran"; } catch (error) { tries[name] = error.constructor.name; } };
  attempt("function", () => Function("return 1")());
  attempt("asyncFunction", () => (async () => {}).constructor("return 1"));
  attempt("eval", () => globalThis.eval("1"));
  attempt("objectPrototype", () => { Object.prototype.polluted = 1; });
  attempt("arrayPrototype", () => { Array.prototype.map = () => []; });
  attempt("promiseThen", () => { Promise.prototype.then = () => {}; });
  const error = await macro.documents.byId("d").rename("x").then(() => "none", (e) => `${e.name}`);
  const logged = Deno.inspect({ nested: [1, new Map([[1, 2]])] });
  return { data: { tries, error, mapped: [1, 2].map((n) => n * 2), logged, json: JSON.stringify({ a: 1 }) } };
}
"#;
    let (outcome, _) = run_gated(&service, source, Some(&[]), gated_environment(&host, None)).await;
    let value = match outcome {
        Outcome::Succeeded { value } => value,
        other => panic!("{other:?}"),
    };
    let data = &value["data"];
    for name in [
        "function",
        "asyncFunction",
        "eval",
        "objectPrototype",
        "arrayPrototype",
        "promiseThen",
    ] {
        assert_eq!(data["tries"][name], "TypeError", "{name}: {value}");
    }
    assert_eq!(data["mapped"], serde_json::json!([2, 4]));
    assert_eq!(data["json"], "{\"a\":1}");
    assert!(data["error"].is_string(), "{value}");
    service.shutdown().await;
}
