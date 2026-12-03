//! A destructive command goes ahead only once the operator types the exact
//! id it acts on.

use std::io::{BufRead, Write};

/// Ask the operator to type `id` to confirm `what`; anything else refuses.
pub fn typed(what: &str, id: &str) -> Result<(), rootcause::Report> {
    print!("{what}. Type `{id}` to go ahead: ");
    std::io::stdout().flush()?;
    let mut typed = String::new();
    std::io::stdin().lock().read_line(&mut typed)?;
    if typed.trim_end_matches(['\r', '\n']) != id {
        return Err(rootcause::report!("not confirmed: nothing changed"));
    }
    Ok(())
}
