//! The spans of a repo create, in their own test binary: `tracing` caches
//! each span callsite's interest per process, so a test elsewhere in the
//! lib suite reaching these callsites with no subscriber first would hide
//! them from this test's subscriber.

use agent_git::domain::ports::RepoStore as _;
use agent_git::domain::template::RenderedFile;
use agent_git::outbound::bare_repo_store::BareRepoStore;
use agent_git::outbound::repo_directories::RepoDirectories;
use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
use tracing::instrument::WithSubscriber as _;
use tracing_subscriber::prelude::*;

#[tokio::test]
async fn create_repo_times_each_phase_and_git_call() {
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let storage = tempfile::tempdir().unwrap();
    let store = BareRepoStore::new(RepoDirectories::new(storage.path().to_path_buf()));
    let agent = MacroUserIdStr::try_from("macro|ada@agents.example".to_owned()).unwrap();

    let created = store
        .create_repo(
            &agent,
            &[RenderedFile {
                path: "agent.json",
                contents: "{}\n".to_owned(),
                executable: false,
            }],
        )
        .with_subscriber(subscriber)
        .await
        .unwrap();
    assert!(created);

    provider.force_flush().unwrap();
    let spans = exporter.get_finished_spans().unwrap();
    let span = |name: &str| {
        spans
            .iter()
            .find(|span| span.name == name)
            .unwrap_or_else(|| panic!("no {name} span"))
    };
    let attribute = |span: &opentelemetry_sdk::trace::SpanData, key: &str| {
        span.attributes
            .iter()
            .find(|value| value.key.as_str() == key)
            .map(|value| value.value.to_string())
    };

    let create = span("agent_git.repo.create");
    assert_eq!(attribute(create, "created").as_deref(), Some("true"));
    for phase in [
        "agent_git.repo.staging",
        "agent_git.repo.init",
        "agent_git.repo.template",
        "agent_git.repo.pack",
        "agent_git.repo.publish",
        "agent_git.repo.cleanup",
    ] {
        assert_eq!(span(phase).parent_span_id, create.span_context.span_id());
    }

    let template = span("agent_git.repo.template");
    let write = span("agent_git.repo.write_files");
    assert_eq!(write.parent_span_id, template.span_context.span_id());
    assert_eq!(attribute(write, "files").as_deref(), Some("1"));
    assert_eq!(attribute(write, "bytes").as_deref(), Some("3"));

    let git_calls: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "agent_git.git")
        .map(|git| {
            let parent = spans
                .iter()
                .find(|span| span.span_context.span_id() == git.parent_span_id)
                .map(|span| span.name.to_string());
            (
                attribute(git, "git.command"),
                attribute(git, "git.exit_code"),
                parent,
            )
        })
        .collect();
    assert_eq!(
        git_calls,
        [
            (
                Some("init".to_owned()),
                Some("0".to_owned()),
                Some("agent_git.repo.init".to_owned())
            ),
            (
                Some("add".to_owned()),
                Some("0".to_owned()),
                Some("agent_git.repo.template".to_owned())
            ),
            (
                Some("commit".to_owned()),
                Some("0".to_owned()),
                Some("agent_git.repo.template".to_owned())
            ),
            (
                Some("repack".to_owned()),
                Some("0".to_owned()),
                Some("agent_git.repo.pack".to_owned())
            ),
        ]
    );

    // Storage paths and the agent's id (an email) stay out of every span.
    for span in &spans {
        for value in &span.attributes {
            let value = value.value.to_string();
            assert!(!value.contains("ada@agents.example"), "{value}");
            assert!(
                !value.contains(&storage.path().display().to_string()),
                "{value}"
            );
        }
    }
}
