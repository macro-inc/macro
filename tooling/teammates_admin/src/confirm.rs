//! A destructive command goes ahead only once the operator types the exact
//! id it acts on.

use std::io::{BufRead, Write};

use crate::cli::Failure;

/// Ask the operator to type `id` to confirm `what`; anything else refuses.
pub fn typed(what: &str, id: &str) -> Result<(), rootcause::Report> {
    if answer(what, id)? != id {
        return Err(rootcause::report!("not confirmed: nothing changed"));
    }
    Ok(())
}

/// Ask the operator to type `id` to confirm `what`, and return what they
/// typed, for a command whose handler checks it.
pub fn answer(what: &str, id: &str) -> Result<String, rootcause::Report> {
    print!("{what}. Type `{id}` to go ahead: ");
    std::io::stdout().flush()?;
    let mut typed = String::new();
    std::io::stdin().lock().read_line(&mut typed)?;
    Ok(typed.trim_end_matches(['\r', '\n']).to_owned())
}

/// What `confirm` a command carries: `id` itself with `--yes`, else what
/// the operator typed when asked; anything but `id` refuses here, before
/// anything is sent.
pub fn confirmed(yes: bool, what: &str, id: &str) -> Result<String, Failure> {
    if yes {
        return Ok(id.to_owned());
    }
    if answer(what, id)? != id {
        return Err(Failure::not_confirmed());
    }
    Ok(id.to_owned())
}
