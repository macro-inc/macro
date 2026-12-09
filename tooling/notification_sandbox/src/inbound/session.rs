//! Interactive sandbox session loop and stdout/stderr rendering helpers.

use std::{io::Write, time::Duration};

use inquire::InquireError;
use notification_core::models::email_notification_digest::{
    StateMachineDecisionC,
    ports::{ClaimResult, MessageId},
};
use rootcause::{Report, report};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::{
    core::{
        config::{Outcome, SandboxConfig},
        ports::{PushPromptRequest, SandboxBackend, SendNotificationOutcome},
        target::TargetRefusal,
    },
    inbound::cli::SandboxAction,
};

const PUSH_PROMPT_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// Channels and cancellation handle shared between the foreground loop and background egress.
pub(crate) struct SessionChannels {
    pub(crate) prompt_rx: mpsc::UnboundedReceiver<PushPromptRequest>,
    pub(crate) egress_log_rx: mpsc::UnboundedReceiver<String>,
    pub(crate) shutdown: CancellationToken,
}

/// Run the interactive sandbox action loop with cooperative cancellation.
pub(crate) async fn run_session<B: SandboxBackend>(
    config: &SandboxConfig,
    backend: &B,
    channels: &mut SessionChannels,
    interactive: bool,
    mut stdout: impl Write,
    mut stderr: impl Write,
) -> Result<Outcome, Report> {
    if !interactive {
        return Err(report!(
            "interactive terminal required for notification_sandbox session"
        ));
    }

    writeln!(stderr, "\nServices wired up. Entering interactive loop.\n")?;
    stderr.flush()?;

    while !channels.shutdown.is_cancelled() {
        drain_egress_log(&mut channels.egress_log_rx, &mut stderr)?;
        if handle_pending_prompts(&mut channels.prompt_rx, &mut stderr)? == PromptControl::Cancelled
        {
            channels.shutdown.cancel();
            break;
        }
        drain_egress_log(&mut channels.egress_log_rx, &mut stderr)?;

        let action =
            match inquire::Select::new("What would you like to do?", SandboxAction::ALL.to_vec())
                .prompt()
            {
                Ok(action) => action,
                Err(InquireError::OperationInterrupted | InquireError::OperationCanceled) => {
                    channels.shutdown.cancel();
                    break;
                }
                Err(err) => return Err(report!("interactive action prompt failed: {err}")),
            };

        if channels.shutdown.is_cancelled() {
            break;
        }

        match action {
            SandboxAction::CreateAndSend => {
                writeln!(stderr, "\n--- Ingress: Creating notification ---\n")?;
                stderr.flush()?;
                match backend.send_sandbox_notification(&config.recipient).await {
                    Ok(outcome) => render_send_outcome(&mut stdout, &outcome)?,
                    Err(err) => writeln!(stderr, "\nIngress failed: {err}")?,
                }
                if drain_push_prompts(
                    &mut channels.prompt_rx,
                    &mut channels.egress_log_rx,
                    &channels.shutdown,
                    &mut stderr,
                )
                .await?
                    == PromptControl::Cancelled
                {
                    channels.shutdown.cancel();
                    break;
                }
            }
            SandboxAction::RunStateMachineC => {
                writeln!(
                    stderr,
                    "\n--- StateMachineC: SNS Failure Reconciliation ---\n"
                )?;
                stderr.flush()?;
                let msg_id = match inquire::Text::new(
                    "Enter SNS message ID to mark as failed (from egress output):",
                )
                .prompt()
                {
                    Ok(id) => id,
                    Err(InquireError::OperationInterrupted | InquireError::OperationCanceled) => {
                        channels.shutdown.cancel();
                        break;
                    }
                    Err(err) => return Err(report!("message ID prompt failed: {err}")),
                };

                if msg_id.trim().is_empty() {
                    writeln!(stderr, "  Skipped (empty message ID).")?;
                } else {
                    match backend.mark_message_as_failed(MessageId(msg_id)).await {
                        Ok(decision) => render_reconcile_decision(&mut stdout, &decision)?,
                        Err(err) => writeln!(stderr, "  -> Error: {err}")?,
                    }
                }
            }
            SandboxAction::PollDigestStatus => {
                writeln!(stderr, "\n--- Poll Email Digests ---\n")?;
                stderr.flush()?;
                let result = backend.poll_email_digests(&config.signing_secret).await?;
                render_digest_poll(&mut stdout, &result)?;
            }
            SandboxAction::Quit => break,
        }

        drain_egress_log(&mut channels.egress_log_rx, &mut stderr)?;
        writeln!(stderr)?;
        stderr.flush()?;
    }

    writeln!(stderr, "\nSandbox complete.")?;
    stderr.flush()?;
    Ok(Outcome::Success)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptControl {
    Continue,
    Cancelled,
}

pub(crate) fn drain_egress_log(
    egress_log_rx: &mut mpsc::UnboundedReceiver<String>,
    stderr: &mut impl Write,
) -> Result<(), Report> {
    while let Ok(line) = egress_log_rx.try_recv() {
        writeln!(stderr, "{line}")?;
    }
    stderr.flush()?;
    Ok(())
}

fn handle_pending_prompts(
    rx: &mut mpsc::UnboundedReceiver<PushPromptRequest>,
    stderr: &mut impl Write,
) -> Result<PromptControl, Report> {
    while let Ok(req) = rx.try_recv() {
        if prompt_push_result(req, stderr)? == PromptControl::Cancelled {
            return Ok(PromptControl::Cancelled);
        }
    }
    Ok(PromptControl::Continue)
}

async fn drain_push_prompts(
    rx: &mut mpsc::UnboundedReceiver<PushPromptRequest>,
    egress_log_rx: &mut mpsc::UnboundedReceiver<String>,
    shutdown: &CancellationToken,
    stderr: &mut impl Write,
) -> Result<PromptControl, Report> {
    loop {
        let next = tokio::select! {
            () = shutdown.cancelled() => return Ok(PromptControl::Cancelled),
            res = tokio::time::timeout(PUSH_PROMPT_DRAIN_TIMEOUT, rx.recv()) => res,
        };

        let Ok(Some(req)) = next else {
            return Ok(PromptControl::Continue);
        };

        if prompt_push_result(req, stderr)? == PromptControl::Cancelled {
            return Ok(PromptControl::Cancelled);
        }
        drain_egress_log(egress_log_rx, stderr)?;
    }
}

fn prompt_push_result(
    req: PushPromptRequest,
    stderr: &mut impl Write,
) -> Result<PromptControl, Report> {
    let prompt = inquire::Confirm::new(&format!("Did push to \"{}\" succeed?", req.endpoint_arn))
        .with_default(true)
        .prompt();

    let succeeded = match prompt {
        Ok(value) => value,
        Err(InquireError::OperationInterrupted | InquireError::OperationCanceled) => {
            let _ = req.reply.send(false);
            return Ok(PromptControl::Cancelled);
        }
        Err(err) => {
            let _ = req.reply.send(false);
            return Err(report!("push result prompt failed: {err}"));
        }
    };

    if succeeded {
        writeln!(stderr, "  -> SUCCESS (message_id: {})", req.message_id)?;
    } else {
        writeln!(stderr, "  -> FAILED")?;
    }
    stderr.flush()?;

    let _ = req.reply.send(succeeded);
    Ok(PromptControl::Continue)
}

pub(crate) fn render_send_outcome(
    mut stdout: impl Write,
    outcome: &SendNotificationOutcome,
) -> Result<(), Report> {
    match outcome {
        SendNotificationOutcome::Created {
            notification_id,
            recipient_count,
        } => {
            writeln!(
                stdout,
                "Ingress complete: notification {notification_id} created for {recipient_count} recipient(s). Published to queue."
            )?;
        }
        SendNotificationOutcome::FilteredOut => {
            writeln!(stdout, "Ingress: no recipients remaining after filtering.")?;
        }
    }
    stdout.flush()?;
    Ok(())
}

pub(crate) fn render_reconcile_decision(
    mut stdout: impl Write,
    decision: &StateMachineDecisionC,
) -> Result<(), Report> {
    match decision {
        StateMachineDecisionC::NoAction => {
            writeln!(
                stdout,
                "StateMachineC: NoAction (not all endpoints have failed yet)"
            )?;
        }
        StateMachineDecisionC::BatchWasQueued(_) => {
            writeln!(
                stdout,
                "StateMachineC: BatchWasQueued (all endpoints failed, added to digest)"
            )?;
        }
    }
    stdout.flush()?;
    Ok(())
}

pub(crate) fn render_digest_poll(
    mut stdout: impl Write,
    result: &ClaimResult<()>,
) -> Result<(), Report> {
    writeln!(stdout, "{result:?}")?;
    stdout.flush()?;
    Ok(())
}

pub(crate) fn write_refusal(
    mut diagnostics: impl Write,
    refusal: &TargetRefusal,
) -> Result<(), Report> {
    writeln!(diagnostics, "notification_sandbox refused: {refusal}")?;
    diagnostics.flush()?;
    Ok(())
}

pub(crate) fn write_error(mut diagnostics: impl Write, error: &Report) -> Result<(), Report> {
    writeln!(
        diagnostics,
        "notification_sandbox failed: {}",
        error.format_current_context()
    )?;
    diagnostics.flush()?;
    Ok(())
}
