//! The Macro project a session works on.
//!
//! A project is what the product calls an initiative: a named group of tasks. A session has
//! at most one project, independent of its task: linking a project replaces the earlier
//! project and leaves the task alone.

use std::pin::Pin;

use macro_user_id::user_id::MacroUserIdStr;
use tracing::Instrument;
use uuid::Uuid;

use super::error::AgentSessionError;
use super::model::AgentSessionId;
use super::ports::{AgentSessionRealtime, AgentSessionRepo};

#[cfg(test)]
mod test;

/// Why a session's project could not be linked.
#[derive(Debug, thiserror::Error)]
pub enum SessionProjectError {
    /// The input names no project in a form this accepts.
    #[error(
        "expected a Macro project id or a project link like https://macro.com/app/initiative/<id>"
    )]
    InvalidProjectReference,
    /// The project does not exist, or the session owner cannot view it.
    #[error("no project found that the session owner can view")]
    ProjectNotFound,
    /// The session could not be read or written.
    #[error(transparent)]
    Session(#[from] AgentSessionError),
    /// The project service failed.
    #[error("{0}")]
    Unavailable(rootcause::Report),
}

/// The app block that shows a project as a mention chip.
const PROJECT_MENTION_BLOCK: &str = "initiative";

type Result<T, E = SessionProjectError> = std::result::Result<T, E>;

/// A project id, parsed from what an agent was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProjectId(Uuid);

impl ProjectId {
    /// Accept a project id, a shared project link (`/app/initiative/{id}`), or a link to the
    /// project in Tasks (`/app/tasks/projects/{id}/...`).
    pub fn parse(input: &str) -> Result<Self> {
        let input = input.trim();
        let id = if let Some((_, id)) = lazy_regex::regex_captures!(
            r"\A(?i:https?)://[^/\s?#]+/app/(?:initiative|tasks/projects)/([^/\s?#]+)(?:/[a-z]+)?/*(?:[?#]\S*)?\z",
            input
        ) {
            id
        } else {
            input
        };
        Uuid::parse_str(id)
            .map(Self)
            .map_err(|_| SessionProjectError::InvalidProjectReference)
    }

    /// Wrap a stored project id.
    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// The project id.
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }
}

/// A project as its viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFacts {
    /// The project id.
    pub id: ProjectId,
    /// The project name.
    pub name: String,
}

/// The project a session was linked to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "ai_tools", derive(schemars::JsonSchema))]
pub struct LinkedProject {
    /// The project id.
    pub project_id: Uuid,
    /// The project name.
    pub name: String,
    /// Link to the project in Macro.
    pub url: String,
    /// Paste this `<m-document-mention>` chip whenever you name the project.
    pub mention: String,
}

/// Projects as a user sees them.
pub trait ProjectDirectory: Send + Sync {
    /// The project, if `viewer` can view it. Fails with
    /// [`SessionProjectError::ProjectNotFound`] when it does not exist or is hidden.
    fn project(
        &self,
        viewer: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> impl Future<Output = Result<ProjectFacts>> + Send;
}

/// Persist a session's project.
pub trait SessionProjectRepo: Send + Sync {
    /// Replace the owner's session project. Returns whether it changed, and
    /// [`SessionProjectError::ProjectNotFound`] when the project is gone by the time it is
    /// written.
    fn set_project(
        &self,
        session: AgentSessionId,
        owner: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> impl Future<Output = Result<bool>> + Send;
}

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Session project operations used by the session MCP tools and HTTP routes.
pub trait SessionProjects: Send + Sync {
    /// Link the owner's session to a project, replacing any earlier one.
    fn link_project<'a>(
        &'a self,
        session: AgentSessionId,
        owner: &'a MacroUserIdStr<'static>,
        project: &'a str,
    ) -> BoxFuture<'a, Result<LinkedProject>>;
}

/// [`SessionProjects`] over the session store, its realtime publisher, and the project domain.
pub struct SessionProjectService<Sessions, Links, Directory, Realtime> {
    sessions: Sessions,
    links: Links,
    directory: Directory,
    realtime: Realtime,
    project_url_base: String,
}

impl<Sessions, Links, Directory, Realtime>
    SessionProjectService<Sessions, Links, Directory, Realtime>
{
    /// Build the service. Project links are `{app_url}/app/initiative/{id}`, the link the app
    /// shares for a project.
    pub fn new(
        sessions: Sessions,
        links: Links,
        directory: Directory,
        realtime: Realtime,
        app_url: &str,
    ) -> Self {
        Self {
            sessions,
            links,
            directory,
            realtime,
            project_url_base: format!("{}/app/initiative", app_url.trim_end_matches('/')),
        }
    }
}

impl<Sessions, Links, Directory, Realtime> SessionProjects
    for SessionProjectService<Sessions, Links, Directory, Realtime>
where
    Sessions: AgentSessionRepo,
    Links: SessionProjectRepo,
    Directory: ProjectDirectory,
    Realtime: AgentSessionRealtime + Send + Sync,
{
    fn link_project<'a>(
        &'a self,
        session: AgentSessionId,
        owner: &'a MacroUserIdStr<'static>,
        project: &'a str,
    ) -> BoxFuture<'a, Result<LinkedProject>> {
        let span = tracing::info_span!(
            "agent.session.link_project",
            agent.session.id = %session,
            project.id = tracing::field::Empty,
        );
        Box::pin(
            async move {
                let stored = self.sessions.get(session).await?;
                if !stored.owner_id.is_user(owner) {
                    return Err(AgentSessionError::Forbidden.into());
                }
                let project = ProjectId::parse(project)?;
                tracing::Span::current().record("project.id", tracing::field::display(project.0));
                let facts = self.directory.project(owner, project).await?;
                let changed = self.links.set_project(session, owner, facts.id).await?;
                if changed {
                    // Persistence is authoritative; viewers refetch on reconnect.
                    if let Err(error) = self.realtime.publish_updated(session).await {
                        tracing::warn!(?error, "could not publish session metadata update");
                    }
                }
                let id = facts.id.0.to_string();
                let mention =
                    mention_utils::serialize::item_mention(&id, &facts.name, PROJECT_MENTION_BLOCK)
                        .map_err(|error| {
                            SessionProjectError::Unavailable(rootcause::report!("{error}"))
                        })?;
                Ok(LinkedProject {
                    url: format!("{}/{id}", self.project_url_base),
                    project_id: facts.id.0,
                    name: facts.name,
                    mention,
                })
            }
            .instrument(span),
        )
    }
}
