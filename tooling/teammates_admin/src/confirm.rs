//! Operator confirmation before a write.

use std::io::{BufRead, IsTerminal, Write};

use service_urls::macro_env::Environment;

use crate::cli::Failure;

/// Fail before discovery reads when the write cannot be confirmed.
pub fn require_terminal(yes: bool) -> Result<(), Failure> {
    if !yes && (!std::io::stdin().is_terminal() || !std::io::stderr().is_terminal()) {
        return Err(Failure::not_confirmed());
    }
    Ok(())
}

/// Return the confirmation expected by the service, after explicit approval.
pub fn confirmed(
    env: Environment,
    yes: bool,
    action: &str,
    target: &str,
) -> Result<String, Failure> {
    require_terminal(yes)?;
    if !yes {
        prompt(
            std::io::stdin().lock(),
            std::io::stderr().lock(),
            env,
            action,
            target,
        )?;
    }
    Ok(target.to_owned())
}

pub(crate) fn prompt(
    mut input: impl BufRead,
    mut diagnostics: impl Write,
    env: Environment,
    action: &str,
    target: &str,
) -> Result<(), Failure> {
    write!(
        diagnostics,
        "[{env}] {action}. Type `{target}` to go ahead: "
    )
    .and_then(|()| diagnostics.flush())
    .map_err(Failure::failed)?;

    let mut answer = String::new();
    input.read_line(&mut answer).map_err(Failure::failed)?;
    let confirmed = answer
        .strip_suffix('\n')
        .is_some_and(|line| line.strip_suffix('\r').unwrap_or(line) == target);
    if !confirmed {
        return Err(Failure::not_confirmed());
    }
    Ok(())
}
