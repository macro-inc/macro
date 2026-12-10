//! The one place proto messages and the API's types meet.
//!
//! API type → proto is infallible (`From`); proto → API type validates
//! (`TryFrom`, or a function for a request whose parts are several
//! arguments) and fails with a [`ConversionError`] naming the field.

use macro_rpc::convert::{ConversionError, date_time, invalid, required, timestamp};
use macro_user_id::cowlike::CowLike;
use uuid::Uuid;

use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubAccessToken, GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation,
    LinkedEmail, MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding,
    ReleasedMicrosoftGrant, StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use crate::generated as proto;

#[cfg(test)]
mod test;

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|error| invalid(field, error))
}

pub(crate) fn fusionauth_user_id(
    value: String,
    field: &'static str,
) -> Result<FusionAuthUserId, ConversionError> {
    FusionAuthUserId::try_new(value).map_err(|error| invalid(field, error))
}

pub(crate) fn linked_email(
    value: String,
    field: &'static str,
) -> Result<LinkedEmail, ConversionError> {
    LinkedEmail::try_new(value).map_err(|error| invalid(field, error))
}

pub(crate) fn identity_provider_name(
    value: String,
) -> Result<IdentityProviderName, ConversionError> {
    IdentityProviderName::try_new(value).map_err(|error| invalid("identity_provider_name", error))
}

pub(crate) fn stripe_customer_id(value: String) -> Result<StripeCustomerId, ConversionError> {
    StripeCustomerId::try_new(value).map_err(|error| invalid("customer_id", error))
}

/// A macro user id as the service has always read it: lowercased first.
pub(crate) fn macro_user_id(
    value: &str,
    field: &'static str,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    MacroUserIdStr::try_from(value.to_lowercase())
        // The id is an email: name the failure, not the value.
        .map_err(|_| invalid(field, "not a macro user id"))
}

fn non_empty_token(value: String, field: &'static str) -> Result<String, ConversionError> {
    if value.is_empty() {
        return Err(invalid(field, "empty"));
    }
    Ok(value)
}

// ProviderTokens.

impl From<MicrosoftGrantBinding> for proto::MicrosoftGrantBinding {
    fn from(binding: MicrosoftGrantBinding) -> Self {
        Self {
            link_id: binding.link_id.to_string(),
            generation: binding.generation,
            sync_generation: binding.sync_generation,
        }
    }
}

impl TryFrom<proto::MicrosoftGrantBinding> for MicrosoftGrantBinding {
    type Error = ConversionError;

    fn try_from(binding: proto::MicrosoftGrantBinding) -> Result<Self, ConversionError> {
        Ok(Self {
            link_id: uuid(&binding.link_id, "link_id")?,
            generation: binding.generation,
            sync_generation: binding.sync_generation,
        })
    }
}

pub(crate) fn binding(
    binding: Option<proto::MicrosoftGrantBinding>,
) -> Result<MicrosoftGrantBinding, ConversionError> {
    required(binding, "binding")?.try_into()
}

impl From<MicrosoftAccessToken> for proto::MicrosoftAccessToken {
    fn from(token: MicrosoftAccessToken) -> Self {
        Self {
            access_token: token.access_token,
            scopes: token.scopes,
            cached: token.cached,
        }
    }
}

impl TryFrom<proto::MicrosoftAccessToken> for MicrosoftAccessToken {
    type Error = ConversionError;

    fn try_from(token: proto::MicrosoftAccessToken) -> Result<Self, ConversionError> {
        Ok(Self {
            access_token: non_empty_token(token.access_token, "token.access_token")?,
            scopes: token.scopes,
            cached: token.cached,
        })
    }
}

pub(crate) fn microsoft_token(
    token: Option<proto::MicrosoftAccessToken>,
) -> Result<MicrosoftAccessToken, ConversionError> {
    required(token, "token")?.try_into()
}

impl From<GoogleAccessToken> for proto::GetGoogleAccessTokenResponse {
    fn from(token: GoogleAccessToken) -> Self {
        Self {
            access_token: token.access_token,
        }
    }
}

impl TryFrom<proto::GetGoogleAccessTokenResponse> for GoogleAccessToken {
    type Error = ConversionError;

    fn try_from(answer: proto::GetGoogleAccessTokenResponse) -> Result<Self, ConversionError> {
        Ok(Self {
            access_token: non_empty_token(answer.access_token, "access_token")?,
        })
    }
}

impl From<GithubLink> for proto::GetGithubLinkResponse {
    fn from(link: GithubLink) -> Self {
        use proto::get_github_link_response::Link;
        let (link, link_id) = match link {
            GithubLink::Linked { link_id, token } => {
                (Link::AccessToken(token.access_token), link_id.to_string())
            }
            GithubLink::ReauthenticationRequired { link_id } => (
                Link::ReauthenticationRequired(proto::ReauthenticationRequired {}),
                link_id.to_string(),
            ),
            GithubLink::NotLinked => (Link::NotLinked(proto::NotLinked {}), String::new()),
        };
        Self {
            link: Some(link),
            link_id,
        }
    }
}

impl TryFrom<proto::GetGithubLinkResponse> for GithubLink {
    type Error = ConversionError;

    fn try_from(answer: proto::GetGithubLinkResponse) -> Result<Self, ConversionError> {
        use proto::get_github_link_response::Link;
        Ok(match required(answer.link, "link")? {
            Link::AccessToken(access_token) => GithubLink::Linked {
                link_id: uuid(&answer.link_id, "link_id")?,
                token: GithubAccessToken {
                    access_token: non_empty_token(access_token, "access_token")?,
                },
            },
            Link::ReauthenticationRequired(proto::ReauthenticationRequired {}) => {
                GithubLink::ReauthenticationRequired {
                    link_id: uuid(&answer.link_id, "link_id")?,
                }
            }
            Link::NotLinked(proto::NotLinked {}) => GithubLink::NotLinked,
        })
    }
}

// AccountLinks.

impl From<CompletedMicrosoftGrant> for proto::CompletedMicrosoftGrant {
    fn from(grant: CompletedMicrosoftGrant) -> Self {
        Self {
            calendar_requested: grant.calendar_requested,
            grant_id: grant.grant_id.to_string(),
            generation: grant.generation,
            owner: grant.owner.to_string(),
            email: grant.email,
            tenant_id: grant.tenant_id,
            mailbox_id: grant.mailbox_id,
            scopes: grant.scopes,
        }
    }
}

impl TryFrom<proto::CompletedMicrosoftGrant> for CompletedMicrosoftGrant {
    type Error = ConversionError;

    fn try_from(grant: proto::CompletedMicrosoftGrant) -> Result<Self, ConversionError> {
        Ok(Self {
            calendar_requested: grant.calendar_requested,
            grant_id: uuid(&grant.grant_id, "grant.grant_id")?,
            generation: grant.generation,
            owner: uuid(&grant.owner, "grant.owner")?,
            email: grant.email,
            tenant_id: grant.tenant_id,
            mailbox_id: grant.mailbox_id,
            scopes: grant.scopes,
        })
    }
}

impl From<ReleasedMicrosoftGrant> for proto::RevokeMicrosoftGrantRequest {
    fn from(grant: ReleasedMicrosoftGrant) -> Self {
        Self {
            grant_id: grant.grant_id.to_string(),
            generation: grant.generation,
            owner: grant.owner,
        }
    }
}

impl TryFrom<proto::RevokeMicrosoftGrantRequest> for ReleasedMicrosoftGrant {
    type Error = ConversionError;

    fn try_from(request: proto::RevokeMicrosoftGrantRequest) -> Result<Self, ConversionError> {
        if request.owner.is_empty() {
            return Err(invalid("owner", "empty"));
        }
        Ok(Self {
            grant_id: uuid(&request.grant_id, "grant_id")?,
            generation: request.generation,
            owner: request.owner,
        })
    }
}

impl From<InboxGrantRelocation> for proto::RelocateInboxGrantRequest {
    fn from(relocation: InboxGrantRelocation) -> Self {
        Self {
            email: relocation.email.into_inner(),
            owner_fusionauth_user_id: relocation.owner_fusionauth_user_id.into_inner(),
            desired_user_id: relocation.desired_user_id.map(FusionAuthUserId::into_inner),
        }
    }
}

impl TryFrom<proto::RelocateInboxGrantRequest> for InboxGrantRelocation {
    type Error = ConversionError;

    fn try_from(request: proto::RelocateInboxGrantRequest) -> Result<Self, ConversionError> {
        Ok(Self {
            email: linked_email(request.email, "email")?,
            owner_fusionauth_user_id: fusionauth_user_id(
                request.owner_fusionauth_user_id,
                "owner_fusionauth_user_id",
            )?,
            desired_user_id: request
                .desired_user_id
                .map(|id| fusionauth_user_id(id, "desired_user_id"))
                .transpose()?,
        })
    }
}

// AiBilling.

pub(crate) fn team_id(scope: SubscriptionScope) -> Option<String> {
    match scope {
        SubscriptionScope::Personal => None,
        SubscriptionScope::Team { team_id } => Some(team_id.to_string()),
    }
}

pub(crate) fn scope(team_id: Option<&str>) -> Result<SubscriptionScope, ConversionError> {
    Ok(match team_id {
        None => SubscriptionScope::Personal,
        Some(team_id) => SubscriptionScope::Team {
            team_id: uuid(team_id, "team_id")?,
        },
    })
}

impl From<SubscriptionPeriod> for proto::SubscriptionPeriod {
    fn from(period: SubscriptionPeriod) -> Self {
        Self {
            start: Some(timestamp(period.start)),
            end: Some(timestamp(period.end)),
        }
    }
}

impl TryFrom<proto::SubscriptionPeriod> for SubscriptionPeriod {
    type Error = ConversionError;

    fn try_from(period: proto::SubscriptionPeriod) -> Result<Self, ConversionError> {
        Ok(Self {
            start: date_time(period.start, "period.start")?,
            end: date_time(period.end, "period.end")?,
        })
    }
}

// TeamAgentOperations.

pub(crate) fn removal_request(
    request: proto::FinishAgentRemovalRequest,
) -> Result<(Uuid, MacroUserIdStr<'static>), ConversionError> {
    Ok((
        uuid(&request.team_id, "team_id")?,
        agent_user_id(&request.agent_user_id)?,
    ))
}

fn agent_user_id(value: &str) -> Result<MacroUserIdStr<'static>, ConversionError> {
    MacroUserIdStr::parse_from_str(value)
        .map(MacroUserIdStr::into_owned)
        .map_err(|_| invalid("agent_user_id", "not a macro user id"))
}

impl From<(ComputerId, EnrollmentGeneration)> for proto::AgentEnrollmentRequest {
    fn from((computer, generation): (ComputerId, EnrollmentGeneration)) -> Self {
        Self {
            computer_id: computer.to_string(),
            generation: Some(generation.get()),
        }
    }
}

impl TryFrom<proto::AgentEnrollmentRequest> for (ComputerId, EnrollmentGeneration) {
    type Error = ConversionError;

    fn try_from(request: proto::AgentEnrollmentRequest) -> Result<Self, ConversionError> {
        Ok((
            ComputerId::new_from_uuid(uuid(&request.computer_id, "computer_id")?),
            EnrollmentGeneration::new(required(request.generation, "generation")?),
        ))
    }
}

impl From<AgentEnrollment> for proto::AgentEnrollment {
    fn from(mut enrollment: AgentEnrollment) -> Self {
        Self {
            agent_user_id: enrollment.agent_user_id.as_ref().to_owned(),
            environment: enrollment.take_environment().into_iter().collect(),
        }
    }
}

impl TryFrom<proto::AgentEnrollment> for AgentEnrollment {
    type Error = ConversionError;

    fn try_from(mut enrollment: proto::AgentEnrollment) -> Result<Self, ConversionError> {
        let agent_user_id = agent_user_id(&enrollment.agent_user_id).inspect_err(|_| {
            use zeroize::Zeroize;

            for value in enrollment.environment.values_mut() {
                value.zeroize();
            }
        })?;
        Ok(Self::new(
            agent_user_id,
            enrollment.environment.into_iter().collect(),
        ))
    }
}
