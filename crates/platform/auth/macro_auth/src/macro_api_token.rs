use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// A Macro-signed API token with optional agent attribution for SDK messages.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, Clone)]
pub struct MacroApiToken {
    /// The expiration time of the token
    pub exp: usize,
    /// The issuer of the token
    /// This is the fuisionauth domain
    pub iss: String,
    /// The root fusionauth id of the user. This is provided from the macro-access-token
    /// root_macro_id which is put into the UserContext
    pub fusion_user_id: String,
    /// The macro user id of the user
    pub macro_user_id: String,
    /// The organization id for the user if they belong to one
    pub macro_organization_id: Option<i32>,
    /// Agent responsible for this user-authorized execution, signed by the harness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<Uuid>,
    /// Self-reported name of the client the user drives the agent through,
    /// such as "Claude Code"; a display label signed with `agent_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_via: Option<String>,
    /// Invocation attribution, signed by the code-mode host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_correlation_id: Option<Uuid>,
    /// Session provenance for managed MCP callers; not an access grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_session_id: Option<Uuid>,
    /// Routine whose run this token acts for, signed by the harness; never
    /// supplied by an API caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_id: Option<Uuid>,
    /// The run of `routine_id` this token acts for: its id, the run's
    /// history record and claim token. Signed by the harness beside
    /// `routine_id` so the AI it spends is attributed to the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_run_id: Option<Uuid>,
    /// The top-level routine the run's spend rolls up to: the parent of a
    /// sub-routine, `routine_id` itself otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_root_id: Option<Uuid>,
    /// The program step, by index, the token was minted for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_step: Option<u16>,
    /// The narrower scope its code-mode session runs in (`SessionScope`'s
    /// stored name in `agent_correlation`), signed by the harness beside
    /// `agent_correlation_id` so services with no database can enforce it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_scope: Option<String>,
    /// The artifact (its document id) whose page this token's calls come
    /// from, signed with an artifact scope in `agent_scope` by the
    /// authentication service's internal issuing route; never supplied by an
    /// API caller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_id: Option<Uuid>,
    /// The routine run this token's work is part of and the chain of
    /// routines that led to it, signed by the harness; never supplied by an
    /// API caller. Unlike `routine_id` it is also signed on an Ask AI
    /// session's tokens, so its writes stay part of the run's chain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine_cascade: Option<RoutineCascade>,
}

/// The `routine_cascade` claim: a routine run's chain as signed. Services
/// turn it into `agent_attribution::Cascade` and drop it, logged, when its
/// path is empty or too long.
#[derive(serde::Serialize, serde::Deserialize, Eq, PartialEq, Debug, Clone)]
pub struct RoutineCascade {
    /// The chain's id: the id of its first run.
    pub id: Uuid,
    /// The run the token's work is part of.
    pub run_id: Uuid,
    /// The chain's routines, first to the run's own.
    pub path: Vec<Uuid>,
}

impl MacroApiToken {
    /// The routine run the token acts for, when it signs one whole.
    pub fn routine_run(&self) -> Option<RoutineRun> {
        Some(RoutineRun {
            routine_id: self.routine_id?,
            run_id: self.routine_run_id?,
            root_id: self.routine_root_id?,
            step: self.routine_step,
        })
    }
}

/// The routine run a token acts for, signed by the harness; never supplied by
/// an API caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutineRun {
    /// The routine.
    pub routine_id: Uuid,
    /// The run: its history record's id.
    pub run_id: Uuid,
    /// The top-level routine its spend rolls up to.
    pub root_id: Uuid,
    /// The program step, by index, when the token is for one.
    pub step: Option<u16>,
}

pub struct EncodeMacroApiTokenArgs {
    /// The fusionauth id
    pub fusionauth_id: String,
    /// The macro user id
    pub macro_user_id: String,
    /// The organization id
    pub organization_id: Option<i32>,
    /// The issuer of the token
    pub issuer: String,
    /// The private key used to sign the token
    pub private_key: String,
    /// The token expiry duration in seconds
    pub expiry_seconds: usize,
    /// Optional agent attribution; never supplied by an API caller.
    pub agent_id: Option<Uuid>,
    /// Optional client label for `agent_id`; never supplied by an API caller.
    pub agent_via: Option<String>,
    /// Optional signed invocation attribution.
    pub agent_correlation_id: Option<Uuid>,
    /// Optional managed MCP session provenance.
    pub agent_session_id: Option<Uuid>,
    /// Routine whose run this token acts for, signed by the harness; never
    /// supplied by an API caller.
    pub routine_id: Option<Uuid>,
    /// The run of `routine_id` the token acts for. Its `routine_id` must be
    /// the same; the claim is dropped otherwise.
    pub routine_run: Option<RoutineRun>,
    /// The correlated session's scope by its stored name; never supplied by
    /// an API caller.
    pub agent_scope: Option<String>,
    /// The routine run's chain the token's work is part of; never supplied
    /// by an API caller.
    pub routine_cascade: Option<RoutineCascade>,
    /// The artifact whose page the token is for; never supplied by an API
    /// caller.
    pub artifact_id: Option<Uuid>,
}

#[tracing::instrument(skip(args))]
pub fn encode_macro_api_token(args: EncodeMacroApiTokenArgs) -> anyhow::Result<String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as usize;

    let run = args
        .routine_run
        .filter(|run| args.routine_id == Some(run.routine_id));
    let claims = MacroApiToken {
        exp: now + args.expiry_seconds,
        agent_id: args.agent_id,
        agent_via: args.agent_via,
        agent_correlation_id: args.agent_correlation_id,
        agent_session_id: args.agent_session_id,
        routine_id: args.routine_id,
        routine_run_id: run.map(|run| run.run_id),
        routine_root_id: run.map(|run| run.root_id),
        routine_step: run.and_then(|run| run.step),
        agent_scope: args.agent_scope,
        routine_cascade: args.routine_cascade,
        artifact_id: args.artifact_id,
        iss: args.issuer.clone(),
        fusion_user_id: args.fusionauth_id.clone(),
        macro_user_id: args.macro_user_id.clone(),
        macro_organization_id: args.organization_id,
    };

    let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
    header.kid = Some("macro".to_string());

    let token = jsonwebtoken::encode(
        &header,
        &claims,
        &jsonwebtoken::EncodingKey::from_rsa_pem(args.private_key.as_ref())
            .context("failed to create encoding key")?,
    )
    .context("failed to encode token")?;

    Ok(token)
}
