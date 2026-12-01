use super::*;

const VERSION: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn bundle(kind: RuntimeUpdateKind) -> RuntimeBundle {
    RuntimeBundle {
        version: VERSION.to_owned(),
        digest: "c".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{VERSION}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        kind,
    }
}

#[test]
fn a_plain_update_sends_the_request_older_guests_accept_and_a_migrate_names_itself() {
    let update = serde_json::to_value(bundle(RuntimeUpdateKind::Update)).unwrap();
    let mut keys: Vec<_> = update.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["digest", "url", "version"]);

    let migrate = serde_json::to_value(bundle(RuntimeUpdateKind::Migrate)).unwrap();
    assert_eq!(migrate["kind"], "migrate");

    let read: RuntimeBundle = serde_json::from_value(update).unwrap();
    assert_eq!(read.kind, RuntimeUpdateKind::Update);
    let read: RuntimeBundle = serde_json::from_value(migrate).unwrap();
    assert_eq!(read.kind, RuntimeUpdateKind::Migrate);
}
