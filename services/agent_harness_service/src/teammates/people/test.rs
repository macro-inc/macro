use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use agent_credentials::{AGENT_TEAMMATES_FLAG, FakeAgentCreators};
use axum::body::{Body, to_bytes};
use axum::http::{Request as HttpRequest, StatusCode};
use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FlagSnapshot, FlagValue};
use macro_authorization_core::models::InternalAuthConfig;
use macro_authorization_core::ports::{NoBotAuthorizer, NoUserApiKeyAuthorizer};
use macro_authorization_core::service::MacroAuthorizationServiceImpl;
use macro_user_id::cowlike::CowLike;
use team_agents_core::models::TeamAgentManager;
use team_agents_core::people::{People, PeopleAnswer, TEAMMATE_PEOPLE_FLAG};
use team_agents_core::ports::TeamAgentManagers;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
use tower::ServiceExt as _;

use super::*;
use crate::computers::screen::tunnel::GuestProgram;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC1));
const OWNER: &str = "macro|owner@example.com";
const AGENT: &str = "macro|ada@agents.example.com";
const AGENT_IN_PATH: &str = "macro%7Cada%40agents.example.com";

fn now() -> DateTime<Utc> {
    "2026-12-04T10:00:00Z".parse().unwrap()
}

/// One invented person, as the program prints them.
const PERSON_ROW: &str = r#"{"key":"0123456789abcdef","userId":"macro|fake@example.com","name":"Invented Person","feeling":{"like":12,"trust":0,"respect":-3},"stance":"warm","known":true,"lastContact":"2026-12-01T09:00:00Z","forgotten":false}"#;

fn list_line() -> String {
    format!(
        r#"{{"v":1,"state":"ready","asOf":"2026-12-04T10:00:00.000Z","people":[{PERSON_ROW}],"unreadable":1,"timings":{{"readMs":4,"computeMs":2,"records":2,"unreadable":1}}}}"#
    )
}

/// How the fake guest behaves.
#[derive(Clone)]
enum Guest {
    /// The exec itself fails.
    Refuses(fn() -> TunnelError),
    /// The program prints `stdout` and exits `code`.
    Prints { stdout: Vec<u8>, code: i32 },
    /// The program never finishes its answer.
    Hangs,
    /// The program exits `code` without reading stdin, which is closed.
    ExitsUnread { code: i32 },
}

/// A stdin whose reader is gone: every write is a broken pipe.
struct ClosedStdin;

impl tokio::io::AsyncWrite for ClosedStdin {
    fn poll_write(
        self: Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        _buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()))
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()))
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::task::Poll::Ready(Err(std::io::ErrorKind::BrokenPipe.into()))
    }
}

/// A fleet exec that records what it was asked and plays `guest`.
struct FakeExec {
    guest: Guest,
    argv: Mutex<Vec<Vec<String>>>,
    stdin: Mutex<Option<DuplexStream>>,
    /// Keeps a hanging program's stdout open.
    held: Mutex<Option<DuplexStream>>,
}

impl FakeExec {
    fn new(guest: Guest) -> Arc<Self> {
        Arc::new(Self {
            guest,
            argv: Mutex::new(Vec::new()),
            stdin: Mutex::new(None),
            held: Mutex::new(None),
        })
    }

    /// Everything the program got on stdin.
    async fn stdin(&self) -> String {
        let mut received = self.stdin.lock().unwrap().take().unwrap();
        let mut text = String::new();
        received.read_to_string(&mut text).await.unwrap();
        text
    }
}

impl GuestExec for FakeExec {
    fn exec<'a>(
        &'a self,
        _computer: ComputerId,
        argv: &'a [&'a str],
    ) -> Pin<Box<dyn Future<Output = Result<GuestProgram, TunnelError>> + Send + 'a>> {
        Box::pin(async move {
            self.argv
                .lock()
                .unwrap()
                .push(argv.iter().map(|arg| (*arg).to_owned()).collect());
            let (stdin, received) = tokio::io::duplex(4096);
            *self.stdin.lock().unwrap() = Some(received);
            match self.guest.clone() {
                Guest::Refuses(error) => Err(error()),
                Guest::Prints { stdout, code } => Ok(GuestProgram {
                    stdin: Box::pin(stdin),
                    stdout: Box::pin(std::io::Cursor::new(stdout)),
                    exit: Box::pin(async move { Ok(code) }),
                }),
                Guest::ExitsUnread { code } => Ok(GuestProgram {
                    stdin: Box::pin(ClosedStdin),
                    stdout: Box::pin(tokio::io::empty()),
                    exit: Box::pin(async move { Ok(code) }),
                }),
                Guest::Hangs => {
                    let (stdout, writer) = tokio::io::duplex(64);
                    *self.held.lock().unwrap() = Some(writer);
                    Ok(GuestProgram {
                        stdin: Box::pin(stdin),
                        stdout: Box::pin(stdout),
                        exit: Box::pin(std::future::pending()),
                    })
                }
            }
        })
    }
}

/// The fleet's awake set, as the screen asks it: `computer` is in it or not.
struct Power(ComputerPower);

impl ScreenWaker for Power {
    fn wake(
        &self,
        _harness: harness_id::HarnessId,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<crate::computers::screen::tunnel::Woken, TunnelError>>
                + Send
                + '_,
        >,
    > {
        unreachable!("a People read never wakes a computer")
    }

    fn power(
        &self,
        _computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = Result<ComputerPower, TunnelError>> + Send + '_>> {
        let power = self.0;
        Box::pin(async move { Ok(power) })
    }

    fn awake(
        &self,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<std::collections::HashSet<ComputerId>, TunnelError>>
                + Send
                + '_,
        >,
    > {
        let power = self.0;
        Box::pin(async move {
            Ok(if power == ComputerPower::Running {
                std::collections::HashSet::from([COMPUTER])
            } else {
                std::collections::HashSet::new()
            })
        })
    }
}

/// Reads through `exec` on a computer that runs.
fn awake(exec: Arc<FakeExec>) -> GuestPeople {
    GuestPeople::new(exec, Arc::new(Power(ComputerPower::Running)))
}

fn prints(stdout: impl Into<Vec<u8>>, code: i32) -> Guest {
    Guest::Prints {
        stdout: stdout.into(),
        code,
    }
}

fn key() -> PersonKey {
    PersonKey::parse("0123456789abcdef").unwrap()
}

#[tokio::test]
async fn it_runs_the_fixed_program_with_one_request_line() {
    let exec = FakeExec::new(prints(list_line() + "\n", 0));
    let people = awake(exec.clone());

    let list = people.list(COMPUTER, now()).await.unwrap();
    assert_eq!(list.as_of, now());
    assert_eq!(list.unreadable, 1);
    assert_eq!(list.people.len(), 1);
    assert_eq!(list.people[0].name, "Invented Person");
    assert_eq!(
        exec.argv.lock().unwrap().clone(),
        [[
            "/run/current-system/sw/bin/env",
            "/run/current-system/sw/bin/macro-agent-people"
        ]]
    );
    assert_eq!(
        exec.stdin().await,
        "{\"op\":\"list\",\"v\":1,\"now\":\"2026-12-04T10:00:00.000Z\"}\n"
    );

    let card_line = r#"{"v":1,"state":"ready","asOf":"2026-12-04T10:00:00Z","person":null,"timings":{"readMs":1,"computeMs":1,"records":1,"unreadable":0}}"#;
    let exec = FakeExec::new(prints(card_line, 0));
    let people = awake(exec.clone());
    let card = people.card(COMPUTER, &key(), now()).await.unwrap();
    assert_eq!(card.person, None);
    assert_eq!(
        exec.stdin().await,
        "{\"op\":\"card\",\"v\":1,\"key\":\"0123456789abcdef\",\"now\":\"2026-12-04T10:00:00.000Z\"}\n"
    );
}

#[tokio::test]
async fn exit_codes_say_why_it_did_not_answer() {
    for (code, expected) in [
        (127, ReadFailure::Outdated),
        (3, ReadFailure::Outdated),
        (2, ReadFailure::Unreachable),
        (1, ReadFailure::Unreachable),
        (137, ReadFailure::Unreachable),
    ] {
        let people = awake(FakeExec::new(prints(list_line(), code)));
        assert_eq!(
            people.list(COMPUTER, now()).await.unwrap_err(),
            expected,
            "exit {code}"
        );
    }
}

/// On Docker, stdin is the `docker exec` CLI's pipe: a program that exits
/// before reading it turns the write into a broken pipe, and the exit code
/// still decides.
#[tokio::test]
async fn a_program_that_exits_without_reading_its_request_is_judged_by_its_exit() {
    for (code, expected) in [
        (127, ReadFailure::Outdated),
        (3, ReadFailure::Outdated),
        (1, ReadFailure::Unreachable),
    ] {
        let people = awake(FakeExec::new(Guest::ExitsUnread { code }));
        assert_eq!(
            people.list(COMPUTER, now()).await.unwrap_err(),
            expected,
            "exit {code}"
        );
    }
}

/// Relief hibernates idle guests, which still read `Ready`: one outside
/// the awake set is asleep, and nothing runs on it.
#[tokio::test]
async fn a_ready_computer_that_is_not_awake_is_asleep_and_never_execd() {
    let exec = FakeExec::new(prints(list_line(), 0));
    let people = GuestPeople::new(exec.clone(), Arc::new(Power(ComputerPower::NotRunning)));
    assert_eq!(
        people.list(COMPUTER, now()).await.unwrap_err(),
        ReadFailure::ComputerOff
    );
    assert_eq!(
        people.card(COMPUTER, &key(), now()).await.unwrap_err(),
        ReadFailure::ComputerOff
    );
    assert!(exec.argv.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_computer_that_went_off_is_asleep_and_a_failed_exec_unreachable() {
    let off = awake(FakeExec::new(Guest::Refuses(|| TunnelError::ComputerOff)));
    assert_eq!(
        off.list(COMPUTER, now()).await.unwrap_err(),
        ReadFailure::ComputerOff
    );
    let failed = awake(FakeExec::new(Guest::Refuses(|| {
        TunnelError::Unreachable("no host".to_owned())
    })));
    assert_eq!(
        failed.list(COMPUTER, now()).await.unwrap_err(),
        ReadFailure::Unreachable
    );
}

#[tokio::test]
async fn an_answer_past_the_cap_is_refused() {
    let at_cap = usize::try_from(MAX_ANSWER_BYTES).unwrap();
    let mut oversized = list_line().into_bytes();
    oversized.resize(at_cap + 1, b' ');
    let people = awake(FakeExec::new(prints(oversized, 0)));
    assert_eq!(
        people.list(COMPUTER, now()).await.unwrap_err(),
        ReadFailure::Unreachable
    );

    // Up to the cap is fine.
    let mut padded = list_line().into_bytes();
    padded.resize(at_cap, b' ');
    let people = awake(FakeExec::new(prints(padded, 0)));
    assert!(people.list(COMPUTER, now()).await.is_ok());
}

#[tokio::test]
async fn a_garbled_answer_is_refused() {
    let two_lines = format!("{}\n{}\n", list_line(), list_line());
    let newer = list_line().replace(r#""v":1"#, r#""v":2"#);
    let not_ready = list_line().replace(r#""state":"ready""#, r#""state":"busy""#);
    let bad_key = list_line().replace("0123456789abcdef", "Ada");
    let no_timings = list_line().replace(
        r#","timings":{"readMs":4,"computeMs":2,"records":2,"unreadable":1}"#,
        "",
    );
    for stdout in [
        String::new(),
        "not json".to_owned(),
        two_lines,
        newer,
        not_ready,
        bad_key,
        no_timings,
    ] {
        let people = awake(FakeExec::new(prints(stdout.clone(), 0)));
        assert_eq!(
            people.list(COMPUTER, now()).await.unwrap_err(),
            ReadFailure::Unreachable,
            "{stdout}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_program_that_hangs_times_out() {
    let exec = FakeExec::new(Guest::Hangs);
    let people = awake(exec.clone());
    assert_eq!(
        people.list(COMPUTER, now()).await.unwrap_err(),
        ReadFailure::Unreachable
    );
    exec.held
        .lock()
        .unwrap()
        .take()
        .unwrap()
        .shutdown()
        .await
        .unwrap();
}

/// The owner manages the agent.
struct ManagedByOwner;

#[derive(Debug, thiserror::Error)]
#[error("never fails")]
struct NeverFails;

impl TeamAgentManagers for ManagedByOwner {
    type Err = NeverFails;

    async fn manager(&self, user: &MacroUserIdStr<'_>) -> Result<TeamAgentManager, NeverFails> {
        Ok(if user.as_ref() == AGENT {
            TeamAgentManager::ManagedBy(MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned())
        } else {
            TeamAgentManager::NotATeammate
        })
    }

    async fn managed_by(
        &self,
        _manager: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, NeverFails> {
        Ok(Vec::new())
    }
}

/// Nobody else is on the team.
struct NoTeam;

impl AgentTeams for NoTeam {
    async fn role_on_team_of(
        &self,
        _person: &MacroUserIdStr<'_>,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamRole>, rootcause::Report> {
        Ok(None)
    }
}

/// The agent's awake computer.
struct Awake;

impl AgentComputers for Awake {
    async fn computer_of(
        &self,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<(ComputerId, ComputerState)>, rootcause::Report> {
        Ok(Some((COMPUTER, ComputerState::Ready)))
    }
}

/// "owner" signs in with a session.
#[derive(Clone)]
struct Sessions;

impl macro_authorization_core::ports::JwtValidator for Sessions {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if jwt != "owner" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: OWNER.to_owned(),
                fusion_user_id: "fusion".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// The People routes for the owner of [`AGENT`], whose computer reads
/// `Ready`, reading through `guest`.
fn owners_routes(guest: GuestPeople) -> axum::Router {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned(),
        Ok(FlagSnapshot::new([
            (TEAMMATE_PEOPLE_FLAG.into(), FlagValue::Boolean(true)),
            (AGENT_TEAMMATES_FLAG.into(), FlagValue::Boolean(true)),
        ])),
    );
    let mut creators = FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned(),
    );
    let people = People::new(ManagedByOwner, NoTeam, Awake, guest, Some(flags), creators);
    let authorization = MacroAuthorizationServiceImpl::new(
        Sessions,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    people_router(PeopleRouterState {
        service: Arc::new(people),
        authorization_state: MacroAuthorizationState::new(Arc::new(authorization)),
    })
}

/// The owner opening the list.
async fn owner_opens_the_list(app: axum::Router) -> (StatusCode, Vec<u8>) {
    let response = app
        .oneshot(
            HttpRequest::builder()
                .uri(format!("/teammates/{AGENT_IN_PATH}/people"))
                .header("authorization", "Bearer owner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, body.to_vec())
}

/// A hibernated computer still reads `Ready`; the owner is told it sleeps,
/// and nothing runs on it.
#[tokio::test]
async fn a_hibernated_computer_answers_asleep_without_an_exec() {
    let exec = FakeExec::new(prints(list_line(), 0));
    let (status, body) = owner_opens_the_list(owners_routes(GuestPeople::new(
        exec.clone(),
        Arc::new(Power(ComputerPower::NotRunning)),
    )))
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "state": "asleep" })
    );
    assert!(exec.argv.lock().unwrap().is_empty());
}

/// A guest the fleet refuses as not running (Firecracker's `invalidState`,
/// when it hibernated after the awake set was read) is asleep too.
#[tokio::test]
async fn a_guest_the_fleet_finds_not_running_answers_asleep() {
    let (status, body) =
        owner_opens_the_list(owners_routes(awake(FakeExec::new(Guest::Refuses(|| {
            TunnelError::ComputerOff
        })))))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({ "state": "asleep" })
    );
}

/// The whole read, route to guest: the owner gets the answer, never
/// cached, and the trace is one connected tree whose fields carry no user
/// id, email, name or person key.
#[tokio::test]
async fn the_owners_read_is_one_trace_with_no_one_in_it() {
    let spans = crate::test_spans::exported_spans();
    let app = owners_routes(awake(FakeExec::new(prints(list_line(), 0))));

    let response = app
        .oneshot(
            HttpRequest::builder()
                .uri(format!("/teammates/{AGENT_IN_PATH}/people"))
                .header("authorization", "Bearer owner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers().get("cache-control").unwrap(), "no-store");
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let answer: PeopleAnswer = serde_json::from_slice(&body).unwrap();
    let PeopleAnswer::Ready(list) = answer else {
        panic!("not ready: {answer:?}");
    };
    assert_eq!(list.people.len(), 1);

    let telemetry_id = agent_credentials::telemetry_id(AGENT);
    let exported = spans.exporter.get_finished_spans().unwrap();
    // Other tests read for the same agent, asleep: this one's read is the
    // one that answered.
    let request = exported
        .iter()
        .find(|span| {
            let has = |key: &str, value: &str| {
                span.attributes.iter().any(|attribute| {
                    attribute.key.as_str() == key && attribute.value.as_str() == value
                })
            };
            span.name == "teammate.people.read_request"
                && has("agent.user.id", telemetry_id.as_str())
                && has("outcome", "ready")
        })
        .expect("the request span was exported");
    let field = |span: &opentelemetry_sdk::trace::SpanData, key: &str| {
        span.attributes
            .iter()
            .find(|attribute| attribute.key.as_str() == key)
            .map(|attribute| attribute.value.as_str().into_owned())
    };
    assert_eq!(field(request, "op").as_deref(), Some("list"));
    assert_eq!(field(request, "outcome").as_deref(), Some("ready"));
    assert_eq!(field(request, "people.count").as_deref(), Some("1"));
    assert_eq!(field(request, "people.unreadable").as_deref(), Some("1"));
    assert_eq!(field(request, "answer.bytes"), Some(body.len().to_string()));

    let trace = request.span_context.trace_id();
    let in_trace: Vec<_> = exported
        .iter()
        .filter(|span| span.span_context.trace_id() == trace)
        .collect();
    for name in [
        "teammate.people.owner_check",
        "teammate.people.exec",
        "teammate.people.guest.read",
        "teammate.people.guest.compute",
    ] {
        assert!(
            in_trace.iter().any(|span| span.name == name),
            "{name} is not in the request's trace"
        );
    }
    let exec = in_trace
        .iter()
        .find(|span| span.name == "teammate.people.exec")
        .unwrap();
    assert_eq!(field(exec, "process.exit.code").as_deref(), Some("0"));
    assert_eq!(field(exec, "computer_id"), Some(COMPUTER.to_string()));

    for span in &in_trace {
        for attribute in &span.attributes {
            let value = attribute.value.as_str();
            for secret in ["@", "macro|", "Invented", "0123456789abcdef"] {
                assert!(
                    !value.contains(secret),
                    "{}.{} carries {secret}: {value}",
                    span.name,
                    attribute.key
                );
            }
        }
    }
}

/// What `packages/teammate/people-view.ts` prints for invented records: the
/// guest's real answers parse into the wire types. `packages/teammate`'s
/// `test/people-view.test.ts` fails when the fixtures drift from the script;
/// regenerate them there with
/// `UPDATE_PEOPLE_FIXTURES=1 bun test test/people-view.test.ts`.
#[tokio::test]
async fn the_guests_own_answers_parse() {
    let people = awake(FakeExec::new(prints(include_str!("fixtures/list.json"), 0)));
    let list = people.list(COMPUTER, now()).await.unwrap();
    assert_eq!(list.people.len(), 2);
    assert_eq!(list.unreadable, 1);

    let people = awake(FakeExec::new(prints(include_str!("fixtures/card.json"), 0)));
    let card = people.card(COMPUTER, &key(), now()).await.unwrap();
    let person = card.person.unwrap();
    assert_eq!(person.row.name, "Invented Person One");
    assert_eq!(person.interaction_count, Some(7));
    assert_eq!(person.interactions.len(), 2);
    assert_eq!(person.interactions[0].summary, "");
    assert!(person.interactions[0].private);
    assert_eq!(person.series.len(), 91);

    // Instants Temporal reads but RFC 3339 doesn't, and a fractional count,
    // as the script normalizes them.
    let people = awake(FakeExec::new(prints(
        include_str!("fixtures/card-normalized.json"),
        0,
    )));
    let card = people.card(COMPUTER, &key(), now()).await.unwrap();
    let person = card.person.unwrap();
    assert_eq!(person.row.name, "Invented Person Two");
    assert_eq!(person.interaction_count, None);
    assert_eq!(
        person.row.last_contact,
        Some("2026-12-04T10:00:00Z".parse().unwrap())
    );
}
