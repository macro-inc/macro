//! Whether the service's Doppler values are all Pulumi's to write, for
//! `code_execution_service_doppler_config` before the first deploy has
//! created its project.

use crate::config::Config;

#[cfg(test)]
mod test;

/// What the deploy will make of a Doppler project that doesn't exist yet.
#[derive(Debug, PartialEq, Eq)]
pub enum Bootstrap {
    /// The platform stacks declare the project and the service's
    /// certificate, and its `Config` needs no Doppler value: the first
    /// deploy makes everything it reads.
    Declared,
    /// Something a person would have to set, and why.
    Missing(String),
}

/// Whether `project` is declared in `doppler-projects` (`doppler_projects`,
/// its `index.ts`) and given a certificate by `internal-pki`
/// (`internal_pki`, its `doppler-projects.ts`), and whether [`Config`]
/// loads with no Doppler value at all.
pub fn bootstrap(project: &str, doppler_projects: &str, internal_pki: &str) -> Bootstrap {
    let quoted = format!("'{project}'");
    if !doppler_projects.contains(&quoted) {
        return Bootstrap::Missing(format!(
            "{project} has no Doppler project and doppler-projects doesn't declare one"
        ));
    }
    if !internal_pki.contains(&quoted) {
        return Bootstrap::Missing(format!(
            "{project} has no Doppler project and internal-pki issues it no certificate"
        ));
    }
    match serde_json::from_value::<Config>(serde_json::json!({})) {
        Ok(_) => Bootstrap::Declared,
        Err(error) => Bootstrap::Missing(format!(
            "{project}'s Config needs a Doppler value no stack writes: {error}"
        )),
    }
}
