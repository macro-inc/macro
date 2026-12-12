//! Async steering executor over [`macrod_core::domain::SteeringTarget`].
//!
//! On Unix, dispatches `HerdrCore` and `HerdrLegacy` targets through
//! [`crate::herdr::cli::HerdrCli`]. On non-Unix platforms (or `ObserveOnly`),
//! returns [`SteeringError::ObserveOnly`].

use macrod_core::domain::{LogicalKey, ScreenSnapshot, SteeringInfo, SteeringTarget};

/// Failure communicating with a steering backend.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SteeringError {
    #[cfg(unix)]
    #[error(transparent)]
    Herdr(#[from] crate::herdr::cli::HerdrError),
    #[error("session is attached in observe-only mode")]
    ObserveOnly,
    #[cfg_attr(
        not(unix),
        expect(dead_code, reason = "legacy Herdr pane errors are Unix-only")
    )]
    #[error("{0}")]
    Unsupported(String),
}

impl SteeringError {
    /// Whether the target terminal/agent no longer exists.
    pub(crate) fn missing_target(&self) -> bool {
        match self {
            #[cfg(unix)]
            Self::Herdr(error) => error.missing_agent(),
            Self::ObserveOnly | Self::Unsupported(_) => false,
        }
    }
}

#[cfg(unix)]
fn herdr_client(
    target: &SteeringTarget,
) -> Result<(crate::herdr::cli::HerdrCli, &str), SteeringError> {
    match target {
        SteeringTarget::HerdrCore {
            bin,
            terminal_id,
            socket,
        } => Ok((
            crate::herdr::cli::HerdrCli::core_with_socket(
                bin.clone(),
                terminal_id.as_str().to_owned(),
                socket.as_ref().map(|s| s.as_path().to_path_buf()),
            ),
            terminal_id.as_str(),
        )),
        SteeringTarget::HerdrLegacy {
            bin,
            pane_id,
            agent_name,
        } => {
            let name = agent_name.as_ref().ok_or_else(|| {
                SteeringError::Unsupported(format!(
                    "legacy Herdr pane {pane_id} has no registered agent name"
                ))
            })?;
            Ok((
                crate::herdr::cli::HerdrCli::new(bin.clone(), None),
                name.as_str(),
            ))
        }
        SteeringTarget::ObserveOnly => Err(SteeringError::ObserveOnly),
    }
}

/// Query the live status of a steered agent.
pub(crate) async fn info(target: &SteeringTarget) -> Result<SteeringInfo, SteeringError> {
    #[cfg(unix)]
    {
        let (cli, name) = herdr_client(target)?;
        Ok(cli.agent_info(name).await?)
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Err(SteeringError::ObserveOnly)
    }
}

/// Submit a prompt to a steered agent's TUI.
pub(crate) async fn send_prompt(target: &SteeringTarget, text: &str) -> Result<(), SteeringError> {
    #[cfg(unix)]
    {
        let (cli, name) = herdr_client(target)?;
        cli.prompt_agent(name, text).await?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (target, text);
        Err(SteeringError::ObserveOnly)
    }
}

/// Read the visible screen text of a steered agent's TUI.
pub(crate) async fn read_screen(target: &SteeringTarget) -> Result<ScreenSnapshot, SteeringError> {
    #[cfg(unix)]
    {
        let (cli, name) = herdr_client(target)?;
        Ok(ScreenSnapshot::new(cli.read_agent(name).await?))
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Err(SteeringError::ObserveOnly)
    }
}

/// Press type-safe [`LogicalKey`]s in a steered agent's TUI.
pub(crate) async fn send_keys(
    target: &SteeringTarget,
    keys: &[LogicalKey],
) -> Result<(), SteeringError> {
    #[cfg(unix)]
    {
        let (cli, name) = herdr_client(target)?;
        let rendered: Vec<_> = keys.iter().map(|key| key.as_herdr_key()).collect();
        let refs: Vec<&str> = rendered.iter().map(AsRef::as_ref).collect();
        cli.send_keys(name, &refs).await?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (target, keys);
        Err(SteeringError::ObserveOnly)
    }
}

/// Interrupt a running turn (`hc interrupt` on Herdr Core, `esc` fallback).
pub(crate) async fn interrupt(target: &SteeringTarget) -> Result<(), SteeringError> {
    #[cfg(unix)]
    {
        let (cli, name) = herdr_client(target)?;
        match cli.interrupt_agent(name).await {
            Ok(()) => Ok(()),
            Err(_) => {
                let esc = LogicalKey::Esc.as_herdr_key();
                cli.send_keys(name, &[esc.as_ref()]).await?;
                Ok(())
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Err(SteeringError::ObserveOnly)
    }
}
