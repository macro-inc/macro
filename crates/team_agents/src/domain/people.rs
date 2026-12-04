//! Who an agent teammate knows, for its owner: the People pane's data.
//!
//! The records are the agent's own files
//! (`packages/teammate/behavior/capabilities/people`), committed and pushed
//! with the rest of its state. This read takes them live from the computer:
//! each read asks it, through [`PeopleReader`], to work out the owner's view
//! at that moment, and hands the answer straight back. Macro stores nothing
//! from the read.
//!
//! Only the teammate's owner reads it: the person who invited it while they
//! are on its team, else the team's owner (the agent's own "authority"
//! rule). Everyone else, a program run (an AI session, the agent itself), a
//! viewer without `enable-teammate-people`, and an agent outside the
//! `enable-agent-teammates` rollout get [`PeopleError::NotFound`], so the
//! answer never says whether a teammate exists.
//!
//! A computer that sleeps is never woken for this: the answer says it is
//! asleep. Only a `Ready`/`AwaitingAgent` computer is read; a hibernated one
//! reads `Paused` here (the roster's `hibernated_at`). Hibernation can start
//! after that read, so the reader also asks the fleet's awake set before it
//! execs, and treats an exec the fleet refuses as not running as
//! [`ReadFailure::ComputerOff`]: both answer asleep, with no error.

use std::future::Future;

use chrono::{DateTime, Utc};
use entity_access::domain::models::TeamRole;
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use serde_repr::{Deserialize_repr, Serialize_repr};

use super::models::{ComputerId, ComputerState, TeamAgentManager};
use super::ports::TeamAgentManagers;

#[cfg(test)]
mod test;

/// The per-user flag that shows the People pane, evaluated for the viewer.
/// The web reads the same key.
pub const TEAMMATE_PEOPLE_FLAG: &str = "enable-teammate-people";

/// Characters in a [`PersonKey`].
const PERSON_KEY_CHARS: usize = 16;

/// A person in the agent's records, opaquely: the first 16 lowercase hex
/// characters of the SHA-256 of their id. Keeps ids (emails) out of URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(try_from = "String", into = "String")]
pub struct PersonKey(String);

/// A string that is no [`PersonKey`].
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("a person key is {PERSON_KEY_CHARS} lowercase hex characters")]
pub struct InvalidPersonKey;

impl PersonKey {
    /// The key, when `raw` is one.
    pub fn parse(raw: &str) -> Result<Self, InvalidPersonKey> {
        let is_key = raw.len() == PERSON_KEY_CHARS
            && raw
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if is_key {
            Ok(Self(raw.to_owned()))
        } else {
            Err(InvalidPersonKey)
        }
    }

    /// The key's text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for PersonKey {
    type Error = InvalidPersonKey;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<PersonKey> for String {
    fn from(key: PersonKey) -> Self {
        key.0
    }
}

/// How the agent feels about someone, -100 to 100 on each dimension; or,
/// on an interaction, what its act moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct Feeling {
    /// Liking.
    pub like: i8,
    /// Trust.
    pub trust: i8,
    /// Respect.
    pub respect: i8,
}

/// The agent's stance toward someone, from its feeling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub enum Stance {
    /// Good feeling.
    Warm,
    /// Neither.
    Neutral,
    /// Bad feeling.
    Cold,
}

/// Where something was said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub enum Channel {
    /// A chat message.
    Chat,
    /// A call.
    Call,
    /// Mail.
    Mail,
}

/// How much an act counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize_repr, Deserialize_repr)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[repr(u8)]
pub enum Importance {
    /// Counts half, fades at the act's pace.
    Minor = 1,
    /// Counts fully.
    Normal = 2,
    /// Counts more, fades four times slower.
    Major = 3,
}

/// One person the agent knows, as the list shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonRow {
    /// Their key, for reading their card.
    pub key: PersonKey,
    /// Their id in the agent's records (`macro|…` for Macro users).
    pub user_id: String,
    /// Their name, as the agent recorded it.
    pub name: String,
    /// How the agent feels about them now.
    pub feeling: Feeling,
    /// Its stance toward them.
    pub stance: Stance,
    /// Whether anything they did moved the agent (and isn't forgotten).
    pub known: bool,
    /// When the agent last dealt with them.
    pub last_contact: Option<DateTime<Utc>>,
    /// Whether they asked to be forgotten.
    pub forgotten: bool,
}

/// How often the agent dealt with someone, by channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct ByChannel {
    /// Chat messages.
    pub chat: u32,
    /// Calls.
    pub call: u32,
    /// Mail.
    pub mail: u32,
}

/// The agent's own words about someone, the shared one only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct Reflection {
    /// When it wrote them.
    pub at: DateTime<Utc>,
    /// The words.
    pub text: String,
}

/// One notable thing someone did, as the agent recorded it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct Interaction {
    /// Opaque; never a message id.
    pub id: String,
    /// When.
    pub at: DateTime<Utc>,
    /// Where; `null` on events recorded before channels were.
    pub channel: Option<Channel>,
    /// One line; empty once forgotten, and for a private one.
    pub summary: String,
    /// The act, by the teammate's act table's name. The table grows with
    /// the teammate runtime, so Macro passes the name through.
    pub act: String,
    /// How much it counts.
    pub importance: Importance,
    /// Said where only the agent and they could see it.
    pub private: bool,
    /// What the act moves.
    pub moved: Feeling,
}

/// The feeling on one day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
pub struct FeelingPoint {
    /// The day's moment it was worked out for.
    pub at: DateTime<Utc>,
    /// Liking.
    pub like: i8,
    /// Trust.
    pub trust: i8,
    /// Respect.
    pub respect: i8,
}

/// Everything the person view shows of someone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonView {
    /// What the list shows.
    #[serde(flatten)]
    pub row: PersonRow,
    /// When the agent first dealt with them.
    pub first_met: Option<DateTime<Utc>>,
    /// How often it dealt with them.
    pub interaction_count: Option<u32>,
    /// How often, by channel.
    pub by_channel: Option<ByChannel>,
    /// When they were forgotten.
    pub forgotten_at: Option<DateTime<Utc>>,
    /// The agent's shared words about them; `null` when stale or none.
    pub reflection: Option<Reflection>,
    /// The notable things they did, newest first.
    pub interactions: Vec<Interaction>,
    /// The feeling over the last 90 days, a point a day, oldest first.
    pub series: Vec<FeelingPoint>,
}

/// The people an agent knows, as its computer worked them out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PeopleList {
    /// The moment the feelings were worked out for.
    pub as_of: DateTime<Utc>,
    /// Everyone it has a record of.
    pub people: Vec<PersonRow>,
    /// Records it couldn't read, skipped.
    pub unreadable: u32,
}

/// One person's card, as the agent's computer worked it out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonCard {
    /// The moment the feelings were worked out for.
    pub as_of: DateTime<Utc>,
    /// The person; `null` when the agent has no record of them.
    pub person: Option<PersonView>,
}

/// Why the agent's people can't be read now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum UnavailableReason {
    /// The agent has no computer, or it isn't set up yet.
    NoComputer,
    /// Its computer failed or isn't answering, so the agent doesn't run.
    AgentStopped,
    /// Its computer's image or runtime predates the People read.
    Outdated,
    /// Its computer didn't answer in time, or answered something unreadable.
    Unreachable,
}

/// `GET /teammates/{agent}/people`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PeopleAnswer {
    /// Read.
    Ready(PeopleList),
    /// Its computer sleeps; it is not woken for this.
    Asleep,
    /// It can't be read now.
    Unavailable {
        /// Why.
        reason: UnavailableReason,
    },
}

/// `GET /teammates/{agent}/people/{person_key}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PersonAnswer {
    /// Read.
    Ready(Box<PersonCard>),
    /// Its computer sleeps; it is not woken for this.
    Asleep,
    /// It can't be read now.
    Unavailable {
        /// Why.
        reason: UnavailableReason,
    },
}

/// Who asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Viewer {
    /// A person, with their own credential.
    Person(MacroUserIdStr<'static>),
    /// A program acting for someone: an AI session, a routine, the agent
    /// itself. Refused: these are the agent's private opinions.
    Program,
}

/// Why a read was refused.
#[derive(Debug, thiserror::Error)]
pub enum PeopleError {
    /// Not the viewer's to read, or no such teammate; the same either way.
    #[error("no such teammate")]
    NotFound,
    /// A lookup failed.
    #[error("internal error: {0}")]
    Internal(rootcause::Report),
}

/// Why a computer didn't answer a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFailure {
    /// It turned out to be off or asleep.
    ComputerOff,
    /// Its image has no People program, or its runtime no People view.
    Outdated,
    /// It failed, timed out, or answered something unreadable.
    Unreachable,
}

/// What to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeopleQuery {
    /// Everyone.
    List,
    /// One person's card.
    Card(PersonKey),
}

/// The agent's computer, which works out the view from its records.
pub trait PeopleReader: Send + Sync + 'static {
    /// Everyone on `computer`, as of `now`.
    fn list(
        &self,
        computer: ComputerId,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PeopleList, ReadFailure>> + Send;

    /// The card of the person `key` on `computer`, as of `now`.
    fn card(
        &self,
        computer: ComputerId,
        key: &PersonKey,
        now: DateTime<Utc>,
    ) -> impl Future<Output = Result<PersonCard, ReadFailure>> + Send;
}

/// The team an agent teammate is on, through its owning crates.
pub trait AgentTeams: Send + Sync + 'static {
    /// The role `person` holds on the team `agent` is on; `None` when
    /// either is on no team, or they are on different ones.
    fn role_on_team_of(
        &self,
        person: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<TeamRole>, rootcause::Report>> + Send;
}

/// The computer an agent runs on.
pub trait AgentComputers: Send + Sync + 'static {
    /// The agent's live computer and where it is; `None` when it has none.
    fn computer_of(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<(ComputerId, ComputerState)>, rootcause::Report>> + Send;
}

/// Reading an agent's people for its owner.
pub trait PeopleService: Send + Sync + 'static {
    /// Everyone `agent` knows.
    fn list(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<PeopleAnswer, PeopleError>> + Send;

    /// One person's card.
    fn card(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
        key: &PersonKey,
    ) -> impl Future<Output = Result<PersonAnswer, PeopleError>> + Send;
}

/// [`PeopleService`] over its ports.
pub struct People<Managers, Teams, Computers, Reader, Flags, Creators> {
    managers: Managers,
    teams: Teams,
    computers: Computers,
    reader: Reader,
    flags: Option<Flags>,
    creators: Creators,
}

impl<Managers, Teams, Computers, Reader, Flags, Creators>
    People<Managers, Teams, Computers, Reader, Flags, Creators>
{
    /// Without `flags`, every read is refused.
    pub fn new(
        managers: Managers,
        teams: Teams,
        computers: Computers,
        reader: Reader,
        flags: Option<Flags>,
        creators: Creators,
    ) -> Self {
        Self {
            managers,
            teams,
            computers,
            reader,
            flags,
            creators,
        }
    }
}

/// A read's outcome, before it is shaped into its answer.
enum Reading<T> {
    Read(T),
    Asleep,
    Unavailable(UnavailableReason),
}

/// Where the agent's computer stands for a read.
enum Reachable {
    At(ComputerId),
    Asleep,
    Unavailable(UnavailableReason),
}

impl<Managers, Teams, Computers, Reader, Flags, Creators>
    People<Managers, Teams, Computers, Reader, Flags, Creators>
where
    Managers: TeamAgentManagers,
    Teams: AgentTeams,
    Computers: AgentComputers,
    Reader: PeopleReader,
    Flags: FeatureFlags + 'static,
    Creators: agent_credentials::AgentCreators + 'static,
{
    /// The person, when they may read `agent`'s people: see the
    /// [module docs](self).
    async fn admit(&self, viewer: Viewer, agent: &MacroUserIdStr<'_>) -> Result<(), PeopleError> {
        let Viewer::Person(person) = viewer else {
            return Err(PeopleError::NotFound);
        };

        if !self.viewer_enabled(&person).await {
            return Err(PeopleError::NotFound);
        }

        if !self.is_owner(&person, agent).await? {
            return Err(PeopleError::NotFound);
        }

        let rolled_out =
            agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), agent)
                .await;
        if !rolled_out {
            return Err(PeopleError::NotFound);
        }

        Ok(())
    }

    /// Whether the People pane is on for the viewer. Fails closed.
    async fn viewer_enabled(&self, person: &MacroUserIdStr<'_>) -> bool {
        let Some(flags) = self.flags.as_ref() else {
            return false;
        };
        flags
            .load(person)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "could not load feature flags; the People pane stays off");
            })
            .is_ok_and(|snapshot| snapshot.is_enabled(TEAMMATE_PEOPLE_FLAG))
    }

    /// Whether `person` owns `agent`: its manager while it has one, else
    /// its team's owner.
    #[tracing::instrument(
        name = "teammate.people.owner_check",
        skip_all,
        fields(teammate.manager = tracing::field::Empty, owner = tracing::field::Empty),
        err
    )]
    async fn is_owner(
        &self,
        person: &MacroUserIdStr<'_>,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, PeopleError> {
        let span = tracing::Span::current();
        let manager =
            self.managers.manager(agent).await.map_err(|error| {
                PeopleError::Internal(rootcause::Report::new(error).into_dynamic())
            })?;

        let owner = match manager {
            TeamAgentManager::NotATeammate => {
                span.record("teammate.manager", "not_a_teammate");
                false
            }
            TeamAgentManager::ManagedBy(manager) => {
                span.record("teammate.manager", "managed");
                manager == *person
            }
            TeamAgentManager::Unmanaged => {
                span.record("teammate.manager", "unmanaged");
                let role = self
                    .teams
                    .role_on_team_of(person, agent)
                    .await
                    .map_err(PeopleError::Internal)?;
                role == Some(TeamRole::Owner)
            }
        };
        span.record("owner", owner);
        Ok(owner)
    }

    /// Where the agent's computer stands. Only an awake one is read: a
    /// sleeping one is never woken, and never execed into.
    async fn reachable(&self, agent: &MacroUserIdStr<'_>) -> Result<Reachable, PeopleError> {
        let computer = self
            .computers
            .computer_of(agent)
            .await
            .map_err(PeopleError::Internal)?;

        let Some((computer, state)) = computer else {
            return Ok(Reachable::Unavailable(UnavailableReason::NoComputer));
        };

        Ok(match state {
            ComputerState::Ready | ComputerState::AwaitingAgent => Reachable::At(computer),
            ComputerState::Paused => Reachable::Asleep,
            ComputerState::Purchasing | ComputerState::SettingUp | ComputerState::Released => {
                Reachable::Unavailable(UnavailableReason::NoComputer)
            }
            ComputerState::Unhealthy | ComputerState::Failed => {
                Reachable::Unavailable(UnavailableReason::AgentStopped)
            }
        })
    }

    /// Admit the viewer, then read the agent's awake computer with `read`.
    async fn read<T, Read, Fut>(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
        read: Read,
    ) -> Result<Reading<T>, PeopleError>
    where
        Read: FnOnce(ComputerId, DateTime<Utc>) -> Fut,
        Fut: Future<Output = Result<T, ReadFailure>>,
    {
        self.admit(viewer, agent).await?;

        let computer = match self.reachable(agent).await? {
            Reachable::At(computer) => computer,
            Reachable::Asleep => return Ok(Reading::Asleep),
            Reachable::Unavailable(reason) => return Ok(Reading::Unavailable(reason)),
        };

        Ok(match read(computer, Utc::now()).await {
            Ok(answer) => Reading::Read(answer),
            Err(ReadFailure::ComputerOff) => Reading::Asleep,
            Err(ReadFailure::Outdated) => Reading::Unavailable(UnavailableReason::Outdated),
            Err(ReadFailure::Unreachable) => Reading::Unavailable(UnavailableReason::Unreachable),
        })
    }
}

impl<Managers, Teams, Computers, Reader, Flags, Creators> PeopleService
    for People<Managers, Teams, Computers, Reader, Flags, Creators>
where
    Managers: TeamAgentManagers,
    Teams: AgentTeams,
    Computers: AgentComputers,
    Reader: PeopleReader,
    Flags: FeatureFlags + 'static,
    Creators: agent_credentials::AgentCreators + 'static,
{
    async fn list(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<PeopleAnswer, PeopleError> {
        let reading = self
            .read(viewer, agent, |computer, now| {
                self.reader.list(computer, now)
            })
            .await?;
        Ok(match reading {
            Reading::Read(list) => PeopleAnswer::Ready(list),
            Reading::Asleep => PeopleAnswer::Asleep,
            Reading::Unavailable(reason) => PeopleAnswer::Unavailable { reason },
        })
    }

    async fn card(
        &self,
        viewer: Viewer,
        agent: &MacroUserIdStr<'_>,
        key: &PersonKey,
    ) -> Result<PersonAnswer, PeopleError> {
        let reading = self
            .read(viewer, agent, |computer, now| {
                self.reader.card(computer, key, now)
            })
            .await?;
        Ok(match reading {
            Reading::Read(card) => PersonAnswer::Ready(Box::new(card)),
            Reading::Asleep => PersonAnswer::Asleep,
            Reading::Unavailable(reason) => PersonAnswer::Unavailable { reason },
        })
    }
}
