//! Explicit stderr confirmation gate before enabling real AWS SNS publishing.

use std::io::{BufRead, Write};

use crate::core::{config::RealSnsConfirmationTarget, target::TargetRefusal};

/// Require explicit operator approval on stderr before enabling real AWS SNS pushes.
///
/// Fails closed with [`TargetRefusal::RealSnsNotConfirmed`] on non-TTY, EOF, I/O error,
/// or any non-affirmative response unless `yes` is true.
pub(crate) fn confirm_real_sns(
    yes: bool,
    interactive: bool,
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    target: &RealSnsConfirmationTarget,
) -> Result<(), TargetRefusal> {
    if yes {
        return Ok(());
    }

    let _ = writeln!(
        diagnostics,
        "WARNING: Real AWS SNS mode will publish live mobile push notifications."
    );
    if let Some(recipient) = &target.recipient {
        let _ = writeln!(diagnostics, "  Recipient: {recipient}");
    } else {
        let _ = writeln!(diagnostics, "  Recipient: <not yet specified>");
    }
    if target.endpoint_arns.is_empty() {
        let _ = writeln!(diagnostics, "  Endpoint ARN(s): <not yet specified>");
    } else {
        let _ = writeln!(diagnostics, "  Endpoint ARN(s):");
        for arn in &target.endpoint_arns {
            let _ = writeln!(diagnostics, "    - {arn}");
        }
    }

    if !interactive {
        let _ = diagnostics.flush();
        return Err(TargetRefusal::RealSnsNotConfirmed);
    }

    if write!(diagnostics, "Confirm real AWS SNS publishing [y/N]: ")
        .and_then(|()| diagnostics.flush())
        .is_err()
    {
        return Err(TargetRefusal::RealSnsNotConfirmed);
    }

    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => return Err(TargetRefusal::RealSnsNotConfirmed),
        Ok(_) => {}
    }

    let trimmed = line.trim_end_matches(['\r', '\n']);
    if trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes") {
        Ok(())
    } else {
        Err(TargetRefusal::RealSnsNotConfirmed)
    }
}
