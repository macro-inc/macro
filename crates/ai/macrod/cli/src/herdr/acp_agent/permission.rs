//! Native permission dialogs answered from Macro. All dialog recognition and
//! permission planning delegates to [`macrod_core::adapter::HarnessAdapter`]
//! and [`macrod_core::permission::PermissionPlan`].

use macrod_core::adapter::DialogRecognition;
use macrod_core::domain::{DialogGeneration, DialogIdentity, ScreenSnapshot};
use macrod_core::permission::{ALLOW, PermissionPlan, selected_option};

use super::*;

impl Adapter {
    /// Ask Macro about the TUI's permission dialog, then press the key for
    /// the answer - unless the dialog was already answered in the window.
    /// A tool the session always allows is approved without asking.
    pub(super) fn ask_permission(
        self: &Arc<Self>,
        session: &Arc<Session>,
        live: &Live,
        tool: Option<OpenTool>,
        generation: DialogGeneration,
        blocked: &Arc<AtomicU64>,
    ) {
        let adapter = self.clone();
        let session = session.clone();
        let name = live.name.clone();
        let blocked = blocked.clone();
        tokio::spawn(async move {
            adapter
                .answer_permission(&session, &name, tool, generation, &blocked)
                .await;
        });
    }

    async fn answer_permission(
        &self,
        session: &Session,
        name: &str,
        tool: Option<OpenTool>,
        generation: DialogGeneration,
        blocked: &AtomicU64,
    ) {
        let Some(herdr) = &self.herdr else {
            return;
        };
        let Ok(before) = herdr.agent_info(name).await else {
            return;
        };
        // The dialog may have been answered in the window before this task
        // ran: only a still-blocked agent on this dialog gets a note or a
        // question, so a moved-on screen never reads as "needs input".
        if before.status != AgentStatus::Blocked
            || blocked.load(Ordering::SeqCst) != generation.value()
        {
            return;
        }
        let Ok(raw_screen) = herdr.read_agent(name).await else {
            return;
        };
        let screen = ScreenSnapshot::new(raw_screen);
        let DialogRecognition::Permission(dialog) =
            self.adapter().classify_dialog(&screen, tool.as_ref())
        else {
            self.notify_update(
                &session.id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": "The native agent needs input in Herdr."},
                }),
            );
            return;
        };
        let identity = DialogIdentity::new(before.state_change_seq, screen);
        let plan = PermissionPlan::build(
            &dialog,
            tool.as_ref(),
            format!("herdr-permission-{}", generation.value()),
        );
        let standing = plan
            .always
            .as_ref()
            .and_then(|always| always.standing_key())
            .is_some_and(|key| lock(&session.always_allowed).contains(key));
        let choice = if standing {
            tracing::info!(
                session_id = %session.id,
                "native permission dialog approved by a standing approval"
            );
            Some(ALLOW.to_owned())
        } else {
            self.call(
                "session/request_permission",
                json!({
                    "sessionId": session.id,
                    "toolCall": {
                        "toolCallId": plan.tool_call_id,
                        "title": plan.title,
                        "status": "pending",
                    },
                    "options": plan.options_json(),
                }),
            )
            .await
            .and_then(Result::ok)
            .and_then(|answer| selected_option(&answer))
        };
        if blocked.load(Ordering::SeqCst) != generation.value() {
            return;
        }
        let Ok(after) = herdr.agent_info(name).await else {
            return;
        };
        let Ok(raw_current) = herdr.read_agent(name).await else {
            return;
        };
        let current_screen = ScreenSnapshot::new(raw_current);
        if !identity.matches(after.state_change_seq, &current_screen, after.status) {
            return;
        }
        let Some((key, remember)) = plan.resolve_choice(choice.as_deref()) else {
            return;
        };
        if blocked.load(Ordering::SeqCst) != generation.value() {
            return;
        }
        let key_str = key.as_herdr_key();
        if let Err(error) = herdr.send_keys(name, &[key_str.as_ref()]).await {
            tracing::warn!(error = %error, "could not answer the agent's permission dialog");
            return;
        }
        if let Some(tool) = remember {
            lock(&session.always_allowed).insert(tool);
        }
    }
}

#[cfg(test)]
mod test;
