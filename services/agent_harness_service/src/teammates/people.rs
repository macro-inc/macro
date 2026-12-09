//! Who an agent teammate knows, for its owner: `team_agents_core::people`
//! over this service's reach into computers. The agent's computer works out
//! the answer from its own records with `macro-agent-people`, a fixed program
//! in the agent image run as the guest's `macro` user; Macro passes the
//! answer through and keeps nothing.
//!
//! The program reads one JSON request line on stdin and prints one JSON
//! answer line. It exits 0 with an answer, 3 when the agent's runtime has no
//! People view, and 2 for a request it can't read; `env` exits 127 on an old
//! image without the program.

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use entity_access_core::models::TeamRole;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use macro_user_id::user_id::MacroUserIdStr;
use serde::de::DeserializeOwned;
use team_agents_core::models::{ComputerId, ComputerState};
use team_agents_core::people::{
    AgentComputers, AgentTeams, PeopleList, PeopleReader, PeopleService, PersonCard, PersonKey,
    ReadFailure,
};
use team_agents_core::ports::Computers as _;
use team_agents_inbound::people_router::{PeopleRouterState, people_router};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tracing::Instrument as _;
use tracing::field::Empty;

use super::HarnessTeams;
use crate::browser_proxies::AgentComputers as FleetComputers;
use crate::computers::screen::tunnel::{ComputerPower, GuestExec, ScreenWaker, TunnelError};

#[cfg(test)]
mod test;

/// The program, through `env` so a missing one exits 127.
const ARGV: [&str; 2] = [
    "/run/current-system/sw/bin/env",
    "/run/current-system/sw/bin/macro-agent-people",
];

/// The most an answer may be: 500 people, or one card of 120 events and
/// 91 days, fit well inside it.
const MAX_ANSWER_BYTES: u64 = 1024 * 1024;

/// How long the program may take, start to exit.
const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// The request and answer format.
const VERSION: u8 = 1;

/// The program's exit when the agent's runtime has no People view.
const NO_PEOPLE_VIEW: i32 = 3;

/// `env`'s exit when the image has no program.
const NO_PROGRAM: i32 = 127;

/// `GET /teammates/{agent_user_id}/people` and `.../people/{person_key}`.
pub(crate) fn router<S, Auth>(
    people: Arc<S>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> axum::Router
where
    S: PeopleService,
    Auth: MacroAuthorizationService,
{
    people_router(PeopleRouterState {
        service: people,
        authorization_state,
    })
}

impl AgentTeams for HarnessTeams {
    async fn role_on_team_of(
        &self,
        person: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamRole>, rootcause::Report> {
        let Some(team) = self.team_of(agent).await? else {
            return Ok(None);
        };
        self.role_on(person, team).await
    }
}

/// An agent's computer: its team's, through hosted_runtimes.
pub(crate) struct TeammateComputers {
    pub(crate) teams: HarnessTeams,
    pub(crate) computers: FleetComputers,
}

impl AgentComputers for TeammateComputers {
    async fn computer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Option<(ComputerId, ComputerState)>, rootcause::Report> {
        let Some(team) = self.teams.team_of(agent).await? else {
            return Ok(None);
        };
        let computer = self
            .computers
            .computer_for_agent(team, agent)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        let Some(computer) = computer else {
            return Ok(None);
        };
        let state = self
            .computers
            .state(team, computer)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?;
        Ok(Some((computer, state)))
    }
}

/// The request line.
#[derive(serde::Serialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Request<'a> {
    List { v: u8, now: String },
    Card { v: u8, key: &'a str, now: String },
}

impl Request<'_> {
    fn name(&self) -> &'static str {
        match self {
            Self::List { .. } => "list",
            Self::Card { .. } => "card",
        }
    }
}

/// The only state the program answers with; anything else is garbled.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum GuestState {
    Ready,
}

/// What the program reports of its own work.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Timings {
    read_ms: u32,
    compute_ms: u32,
    records: u32,
    unreadable: u32,
}

/// The answer line: the view, wrapped.
#[derive(serde::Deserialize)]
struct Answer<T> {
    v: u8,
    #[serde(rename = "state")]
    _state: GuestState,
    timings: Timings,
    #[serde(flatten)]
    view: T,
}

/// Why the program's answer was refused, for the span: never its text,
/// which can quote people's records.
#[derive(Debug, Clone, Copy, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum Refused {
    ComputerOff,
    ExecFailed,
    Timeout,
    Oversized,
    Outdated,
    BadRequest,
    Failed,
    Garbled,
}

impl Refused {
    fn failure(self) -> ReadFailure {
        match self {
            Self::ComputerOff => ReadFailure::ComputerOff,
            Self::Outdated => ReadFailure::Outdated,
            Self::ExecFailed
            | Self::Timeout
            | Self::Oversized
            | Self::BadRequest
            | Self::Failed
            | Self::Garbled => ReadFailure::Unreachable,
        }
    }
}

/// The program's raw answer: its stdout and exit code.
struct Ran {
    stdout: Vec<u8>,
    code: i32,
}

/// Reads people on computers through the fleet's exec as `macro`, only on
/// a computer that runs now.
pub(crate) struct GuestPeople {
    exec: Arc<dyn GuestExec>,
    power: Arc<dyn ScreenWaker>,
}

impl GuestPeople {
    /// Ask guests through `exec`, once `power` says they run.
    pub(crate) fn new(exec: Arc<dyn GuestExec>, power: Arc<dyn ScreenWaker>) -> Self {
        Self { exec, power }
    }

    /// Run the program on `computer` with `request` and take its answer.
    async fn ask<T: DeserializeOwned>(
        &self,
        computer: ComputerId,
        request: Request<'_>,
    ) -> Result<T, ReadFailure> {
        let span = tracing::info_span!(
            "teammate.people.exec",
            computer_id = %computer,
            computer.guest.image = Empty,
            op = request.name(),
            process.exit.code = Empty,
            guest.stdout_bytes = Empty,
            outcome = Empty,
            otel.status_code = Empty,
        );
        let asked = async {
            let ran = match tokio::time::timeout(READ_TIMEOUT, self.run(computer, &request)).await {
                Ok(ran) => ran?,
                Err(_) => return Err(Refused::Timeout),
            };
            let span = tracing::Span::current();
            span.record("process.exit.code", i64::from(ran.code));
            span.record(
                "guest.stdout_bytes",
                i64::try_from(ran.stdout.len()).unwrap_or(i64::MAX),
            );
            match ran.code {
                0 => parse(&ran.stdout),
                NO_PROGRAM | NO_PEOPLE_VIEW => Err(Refused::Outdated),
                2 => Err(Refused::BadRequest),
                _ => Err(Refused::Failed),
            }
        }
        .instrument(span.clone())
        .await;

        match asked {
            Ok(view) => {
                span.record("outcome", "answered");
                Ok(view)
            }
            Err(refused) => {
                let outcome: &'static str = refused.into();
                span.record("outcome", outcome);
                let failure = refused.failure();
                if failure == ReadFailure::Unreachable {
                    span.record("otel.status_code", "ERROR");
                    tracing::warn!(parent: &span, outcome, "a teammate's computer did not answer its People read");
                }
                Err(failure)
            }
        }
    }

    /// Start the program, send the request, and read its answer to the end
    /// (or past the cap).
    async fn run(&self, computer: ComputerId, request: &Request<'_>) -> Result<Ran, Refused> {
        let mut line = serde_json::to_vec(request).map_err(|_| Refused::BadRequest)?;
        line.push(b'\n');

        // A hibernated or paused computer reads `Ready` to its lifecycle:
        // the awake set (as the screen asks it) says whether it sleeps, and
        // a sleeping one is never exec'd into, so never woken.
        let power = self
            .power
            .power(computer)
            .await
            .map_err(|error| match error {
                TunnelError::ComputerOff => Refused::ComputerOff,
                TunnelError::Unreachable(_) | TunnelError::MissingMarker | TunnelError::Timeout => {
                    Refused::ExecFailed
                }
            })?;
        if power == ComputerPower::NotRunning {
            return Err(Refused::ComputerOff);
        }

        let mut program = self
            .exec
            .exec(computer, &ARGV)
            .await
            .map_err(|error| match error {
                TunnelError::ComputerOff => Refused::ComputerOff,
                TunnelError::Unreachable(_) | TunnelError::MissingMarker | TunnelError::Timeout => {
                    Refused::ExecFailed
                }
            })?;

        // The request is one short line: written whole before the answer is
        // read, then stdin closes so the program sees its end. A program
        // that exits without reading it (`env`'s 127 on an old image, the
        // program's 3 on an old runtime) may have closed stdin first, so a
        // failed write is not the answer: the exit code is.
        if program.stdin.write_all(&line).await.is_ok() {
            let _closed = program.stdin.shutdown().await;
        }
        drop(program.stdin);

        let mut stdout = Vec::new();
        (&mut program.stdout)
            .take(MAX_ANSWER_BYTES + 1)
            .read_to_end(&mut stdout)
            .await
            .map_err(|_| Refused::ExecFailed)?;
        if stdout.len() as u64 > MAX_ANSWER_BYTES {
            return Err(Refused::Oversized);
        }
        drop(program.stdout);

        let code = program.exit.await.map_err(|_| Refused::ExecFailed)?;
        Ok(Ran { stdout, code })
    }
}

/// The view in one answer line, with the program's timings as child spans
/// of the exec span (current).
fn parse<T: DeserializeOwned>(stdout: &[u8]) -> Result<T, Refused> {
    let line = stdout.trim_ascii();
    let more_than_one_line = line.contains(&b'\n');
    if line.is_empty() || more_than_one_line {
        return Err(Refused::Garbled);
    }

    let answer: Answer<T> = serde_json::from_slice(line).map_err(|error| {
        // Only the kind: the error's text can quote the records.
        tracing::warn!(error.kind = ?error.classify(), "a teammate's People answer did not parse");
        Refused::Garbled
    })?;
    if answer.v != VERSION {
        return Err(Refused::Garbled);
    }

    let timings = &answer.timings;
    tracing::info_span!(
        "teammate.people.guest.read",
        guest.duration_ms = i64::from(timings.read_ms),
        people.records = i64::from(timings.records),
        people.unreadable = i64::from(timings.unreadable),
    )
    .in_scope(|| {});
    tracing::info_span!(
        "teammate.people.guest.compute",
        guest.duration_ms = i64::from(timings.compute_ms),
    )
    .in_scope(|| {});

    Ok(answer.view)
}

/// The harness's moment, which the program works the feelings out for.
fn moment(now: DateTime<Utc>) -> String {
    now.to_rfc3339_opts(SecondsFormat::Millis, true)
}

impl PeopleReader for GuestPeople {
    async fn list(
        &self,
        computer: ComputerId,
        now: DateTime<Utc>,
    ) -> Result<PeopleList, ReadFailure> {
        self.ask(
            computer,
            Request::List {
                v: VERSION,
                now: moment(now),
            },
        )
        .await
    }

    async fn card(
        &self,
        computer: ComputerId,
        key: &PersonKey,
        now: DateTime<Utc>,
    ) -> Result<PersonCard, ReadFailure> {
        self.ask(
            computer,
            Request::Card {
                v: VERSION,
                key: key.as_str(),
                now: moment(now),
            },
        )
        .await
    }
}
