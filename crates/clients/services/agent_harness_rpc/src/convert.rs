//! The one place proto messages and the API's types meet.
//!
//! API type → proto is infallible (`From`); proto → API type validates
//! (`TryFrom`, or a function for a request whose parts are several
//! arguments) and fails with a [`ConversionError`] naming the field.

use macro_rpc::convert::{ConversionError, enumeration, invalid, required};
use uuid::Uuid;

use crate::api::{
    AgentRepo, MacroUserIdStr, Owner, PersonaSeed, ProfileChange, PurgeOutcome, RepoToken,
};
use crate::generated as proto;

#[cfg(test)]
mod test;

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|error| invalid(field, error))
}

/// A Macro user id, as the HTTP routes read it: exactly as sent.
pub(crate) fn macro_user_id(
    value: String,
    field: &'static str,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    MacroUserIdStr::try_from(value)
        // The id is an email: name the failure, not the value.
        .map_err(|_| invalid(field, "not a macro user id"))
}

pub(crate) fn repo_token(value: String, field: &'static str) -> Result<RepoToken, ConversionError> {
    RepoToken::new(value).map_err(|error| invalid(field, error))
}

pub(crate) fn agent_repo(
    agent_user_id: String,
    team_id: &str,
) -> Result<AgentRepo, ConversionError> {
    Ok(AgentRepo {
        agent_user_id: macro_user_id(agent_user_id, "agent_user_id")?,
        team_id: uuid(team_id, "team_id")?,
    })
}

// AgentRepos.

impl From<PersonaSeed> for proto::PersonaSeed {
    fn from(seed: PersonaSeed) -> Self {
        Self {
            creator_id: seed.creator_id.map(String::from),
            name: seed.name,
            job_description: seed.job_description,
            personality: seed.personality,
            voice: seed.voice,
        }
    }
}

impl TryFrom<proto::PersonaSeed> for PersonaSeed {
    type Error = ConversionError;

    fn try_from(seed: proto::PersonaSeed) -> Result<Self, ConversionError> {
        Ok(Self {
            creator_id: seed
                .creator_id
                .map(|creator| macro_user_id(creator, "creator_id"))
                .transpose()?,
            name: seed.name,
            job_description: seed.job_description,
            personality: seed.personality,
            voice: seed.voice,
        })
    }
}

pub(crate) fn create_repo_request(repo: AgentRepo, seed: PersonaSeed) -> proto::CreateRepoRequest {
    proto::CreateRepoRequest {
        agent_user_id: repo.agent_user_id.into(),
        team_id: repo.team_id.to_string(),
        seed: Some(seed.into()),
    }
}

impl TryFrom<proto::CreateRepoRequest> for (AgentRepo, PersonaSeed) {
    type Error = ConversionError;

    fn try_from(request: proto::CreateRepoRequest) -> Result<Self, ConversionError> {
        let repo = agent_repo(request.agent_user_id, &request.team_id)?;
        let seed = required(request.seed, "seed")?.try_into()?;
        Ok((repo, seed))
    }
}

pub(crate) fn ensure_repo_request(
    repo: AgentRepo,
    seed: PersonaSeed,
    token: &RepoToken,
) -> proto::EnsureRepoRequest {
    proto::EnsureRepoRequest {
        agent_user_id: repo.agent_user_id.into(),
        team_id: repo.team_id.to_string(),
        seed: Some(seed.into()),
        token: token.expose().to_owned(),
    }
}

impl TryFrom<proto::EnsureRepoRequest> for (AgentRepo, PersonaSeed, RepoToken) {
    type Error = ConversionError;

    fn try_from(request: proto::EnsureRepoRequest) -> Result<Self, ConversionError> {
        let repo = agent_repo(request.agent_user_id, &request.team_id)?;
        let seed = required(request.seed, "seed")?.try_into()?;
        let token = repo_token(request.token, "token")?;
        Ok((repo, seed, token))
    }
}

pub(crate) fn set_profile_request(
    repo: AgentRepo,
    change: ProfileChange,
) -> proto::SetProfileRequest {
    proto::SetProfileRequest {
        agent_user_id: repo.agent_user_id.into(),
        team_id: repo.team_id.to_string(),
        name: change.name,
        job_description: change.job_description,
    }
}

impl TryFrom<proto::SetProfileRequest> for (AgentRepo, ProfileChange) {
    type Error = ConversionError;

    fn try_from(request: proto::SetProfileRequest) -> Result<Self, ConversionError> {
        let repo = agent_repo(request.agent_user_id, &request.team_id)?;
        if request.name.is_none() && request.job_description.is_none() {
            return Err(invalid(
                "name",
                "a profile change sets a name or a job description",
            ));
        }
        Ok((
            repo,
            ProfileChange {
                name: request.name,
                job_description: request.job_description,
            },
        ))
    }
}

// OwnedEntities.

impl From<Owner> for proto::Owner {
    fn from(owner: Owner) -> Self {
        use model_owner::OwnerType;
        use proto::owner::Kind;
        let principal = owner.principal_id();
        let kind = match owner.owner_type() {
            OwnerType::User => Kind::User(principal),
            OwnerType::Bot => Kind::Bot(principal),
            OwnerType::Team => Kind::Team(principal),
        };
        Self { kind: Some(kind) }
    }
}

impl TryFrom<proto::Owner> for Owner {
    type Error = ConversionError;

    fn try_from(owner: proto::Owner) -> Result<Self, ConversionError> {
        use model_owner::OwnerType;
        use proto::owner::Kind;
        let (owner_type, value) = match required(owner.kind, "owner")? {
            Kind::User(user) => (OwnerType::User, user),
            Kind::Bot(bot) => (OwnerType::Bot, bot),
            Kind::Team(team) => (OwnerType::Team, team),
        };
        // A user id is an email: name the failure, not the value.
        Owner::parse(owner_type, &value).map_err(|_| invalid("owner", "not an owner of its kind"))
    }
}

pub(crate) fn purge_owned_request(id: Uuid, owner: Owner) -> proto::PurgeOwnedRequest {
    proto::PurgeOwnedRequest {
        id: id.to_string(),
        owner: Some(owner.into()),
    }
}

impl TryFrom<proto::PurgeOwnedRequest> for (Uuid, Owner) {
    type Error = ConversionError;

    fn try_from(request: proto::PurgeOwnedRequest) -> Result<Self, ConversionError> {
        let id = uuid(&request.id, "id")?;
        let owner = required(request.owner, "owner")?.try_into()?;
        Ok((id, owner))
    }
}

impl From<PurgeOutcome> for proto::PurgeOwnedResponse {
    fn from(outcome: PurgeOutcome) -> Self {
        let outcome = match outcome {
            PurgeOutcome::Purged => proto::PurgeOutcome::Purged,
            PurgeOutcome::OwnedElsewhere => proto::PurgeOutcome::OwnedElsewhere,
        };
        Self {
            outcome: outcome.into(),
        }
    }
}

impl TryFrom<proto::PurgeOwnedResponse> for PurgeOutcome {
    type Error = ConversionError;

    fn try_from(response: proto::PurgeOwnedResponse) -> Result<Self, ConversionError> {
        enumeration(response.outcome, "outcome", |outcome| match outcome {
            proto::PurgeOutcome::Unspecified => None,
            proto::PurgeOutcome::Purged => Some(PurgeOutcome::Purged),
            proto::PurgeOutcome::OwnedElsewhere => Some(PurgeOutcome::OwnedElsewhere),
        })
    }
}
