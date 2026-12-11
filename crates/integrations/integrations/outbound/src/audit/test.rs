use super::*;
use integrations_core::models::{ConnectorId, ConnectorKey};
use integrations_core::served::{Actor, CallScope, CallStatus, ConnectionRef, Endpoint, ServedBy};
use integrations_core::serving::SourceAppId;
use integrations_core::source::SourceId;
use macro_user_id::user_id::MacroUserIdStr;
use std::io::Write;
use std::sync::{Arc, Mutex};

/// Everything the subscriber writes.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl Write for Written {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn one_event_per_call_with_who_served_it_and_no_email() {
    let written = Written::default();
    let writer = written.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(move || writer.clone())
        .with_ansi(false)
        .finish();
    let user = MacroUserIdStr::parse_from_str("macro|someone@example.com").unwrap();
    let scope = CallScope::new(
        &user,
        Actor::Import {
            job: "job-1".to_owned(),
        },
        &ConnectorKey::App(ConnectorId::parse("notion").unwrap()),
        Endpoint::Api,
    );
    let by = ServedBy::new(
        SourceId::new("vendor"),
        SourceAppId::parse("notion").unwrap(),
        ConnectionRef::new("conn-1"),
    );

    tracing::subscriber::with_default(subscriber, || {
        TracingAuditSink.record(scope.served(
            by,
            "POST",
            "/v1/search",
            CallStatus::Http(200),
            std::time::Duration::from_millis(12),
        ));
    });

    let text = String::from_utf8(written.0.lock().unwrap().clone()).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains(AUDIT_TARGET), "{text}");
    for field in [
        "source=\"vendor\"",
        "source_app=\"notion\"",
        "connection=conn-1",
        "actor=\"import_job\"",
        "actor_id=\"job-1\"",
        "integration=\"notion\"",
        "endpoint=api",
        "path=/v1/search",
        "status=200",
    ] {
        assert!(text.contains(field), "{field} missing from {text}");
    }
    assert!(!text.contains("someone"), "{text}");
    assert!(text.contains(&OwnerRefText::of(&user)), "{text}");
}

/// The owner as the event writes it.
struct OwnerRefText;

impl OwnerRefText {
    fn of(user: &MacroUserIdStr<'_>) -> String {
        format!("owner={}", integrations_core::served::OwnerRef::of(user))
    }
}
