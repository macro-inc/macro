//! A routine's code step reaching the apps its routine declares.
//!
//! A code step runs in no session: its credential is signed for its routine.
//! It reaches exactly the apps the routine's program declares
//! (`mcp_servers`) that its owner has connected, in the owner's accounts,
//! while a run of the routine is in progress, and under the rules the
//! routine's Ask AI step runs under (the egress's
//! `RoutineMcpExchange`). A dry run lists the apps and their tools and calls
//! none: no rule marks a connected app's tool as one that only reads, and a
//! dry run's Ask AI step never runs at all.

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use tracing::Instrument as _;

use super::{CallConnectedTool, ConnectedApp, ConnectedTool, ConnectedToolResult};
use crate::domain::CodeModeError;

#[cfg(test)]
mod test;

/// A routine as its code steps' apps need it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaringRoutine {
    /// Whose accounts its code reaches.
    pub owner: MacroUserIdStr<'static>,
    /// The apps its program declares, connected or not.
    pub apps: Vec<ConnectedApp>,
    /// Its run in progress, if it has one.
    pub run: Option<Uuid>,
}

/// Looks routines up.
#[async_trait]
pub trait RoutineRuns: Send + Sync + 'static {
    /// `routine`, or `None` when there is no such routine.
    async fn routine(&self, routine: Uuid) -> Result<Option<DeclaringRoutine>, CodeModeError>;
}

/// An admitted code step's use of its routine's apps.
#[derive(Clone, Debug)]
pub struct RoutineAppUse {
    /// The routine.
    pub routine: Uuid,
    /// The run in progress; a dry run's own id, since it belongs to none.
    pub run: Uuid,
    /// Whether this is a dry run, which calls no tool.
    pub dry_run: bool,
    /// The routine's owner, whose accounts it spends.
    pub owner: MacroUserIdStr<'static>,
    /// The declared apps the owner has connected: all it may reach.
    pub apps: Vec<ConnectedApp>,
}

/// The owner's connected apps, reached through the harness egress.
#[async_trait]
pub trait RoutineAppTools: Send + Sync + 'static {
    /// Those of `apps` that `owner` has a usable connection to.
    async fn connected(
        &self,
        owner: &MacroUserIdStr<'static>,
        apps: &[ConnectedApp],
    ) -> Result<Vec<ConnectedApp>, CodeModeError>;
    /// The tools `app` serves.
    async fn tools(
        &self,
        usage: &RoutineAppUse,
        app: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError>;
    /// Call one of `app`'s tools in the owner's account.
    async fn call(
        &self,
        usage: &RoutineAppUse,
        app: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError>;
}

/// What a code step's request says about itself, from its signed
/// credential alone.
#[derive(Clone, Copy, Debug)]
pub struct RoutineCaller<'a> {
    /// The credential's user.
    pub user: &'a MacroUserIdStr<'static>,
    /// The routine the credential is signed for (`routine_id`), if any.
    pub signed_routine: Option<Uuid>,
    /// Whether the credential is a routine dry run's (`dry_run` scope).
    pub dry_run: bool,
}

/// Admits a code step's requests for its routine's apps.
#[derive(Clone)]
pub struct RoutineAppService {
    runs: std::sync::Arc<dyn RoutineRuns>,
    tools: std::sync::Arc<dyn RoutineAppTools>,
}

impl RoutineAppService {
    /// Bind the routine lookup and the egress adapter.
    pub fn new(
        runs: std::sync::Arc<dyn RoutineRuns>,
        tools: std::sync::Arc<dyn RoutineAppTools>,
    ) -> Self {
        Self { runs, tools }
    }

    /// Admit only a credential signed for `routine`, held by its owner,
    /// while a run of it is in progress or in a dry run of it.
    async fn admit(
        &self,
        caller: RoutineCaller<'_>,
        routine: Uuid,
    ) -> Result<RoutineAppUse, CodeModeError> {
        if caller.signed_routine != Some(routine) {
            return Err(CodeModeError::Forbidden);
        }
        let found = self
            .runs
            .routine(routine)
            .await?
            .ok_or(CodeModeError::NotFound)?;
        if found.owner != *caller.user {
            return Err(CodeModeError::Forbidden);
        }
        let run = match (caller.dry_run, found.run) {
            (true, _) => Uuid::now_v7(),
            (false, Some(run)) => run,
            (false, None) => return Err(CodeModeError::Forbidden),
        };
        let apps = self.tools.connected(&found.owner, &found.apps).await?;
        Ok(RoutineAppUse {
            routine,
            run,
            dry_run: caller.dry_run,
            owner: found.owner,
            apps,
        })
    }

    /// The declared app named `key`, when the owner has it connected.
    fn app<'a>(usage: &'a RoutineAppUse, key: &str) -> Result<&'a ConnectedApp, CodeModeError> {
        usage
            .apps
            .iter()
            .find(|app| app.key == key)
            .ok_or(CodeModeError::NotFound)
    }

    /// The apps the routine declares that its owner has connected.
    pub async fn apps(
        &self,
        caller: RoutineCaller<'_>,
        routine: Uuid,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        Ok(self.admit(caller, routine).await?.apps)
    }

    /// The tools one of those apps serves.
    pub async fn tools(
        &self,
        caller: RoutineCaller<'_>,
        routine: Uuid,
        key: &str,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let usage = self.admit(caller, routine).await?;
        let app = Self::app(&usage, key)?;
        self.tools.tools(&usage, app).await
    }

    /// Call one of an app's tools. Records the routine, the run, the app,
    /// the tool and how it ended; never its arguments or result.
    pub async fn call(
        &self,
        caller: RoutineCaller<'_>,
        routine: Uuid,
        key: &str,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let span = tracing::info_span!(
            "routine.connected_app_call",
            routine.id = %routine,
            routine.run_id = tracing::field::Empty,
            routine.dry_run = caller.dry_run,
            app.key = %key,
            tool.name = %call.tool,
            outcome = tracing::field::Empty,
        );
        let result = async {
            let usage = self.admit(caller, routine).await?;
            tracing::Span::current().record("routine.run_id", tracing::field::display(usage.run));
            if usage.dry_run {
                return Err(CodeModeError::Invalid(
                    "A dry run makes no connected-app calls.".to_owned(),
                ));
            }
            let app = Self::app(&usage, key)?;
            self.tools.call(&usage, app, call).await
        }
        .instrument(span.clone())
        .await;
        let outcome = match &result {
            Ok(answer) if answer.is_error => "tool_error",
            Ok(_) => "ok",
            Err(CodeModeError::Forbidden | CodeModeError::NotFound | CodeModeError::Invalid(_)) => {
                "refused"
            }
            Err(CodeModeError::ConnectedAppRateLimited { .. }) => "rate_limited",
            Err(_) => "failed",
        };
        span.record("outcome", outcome);
        result
    }
}
