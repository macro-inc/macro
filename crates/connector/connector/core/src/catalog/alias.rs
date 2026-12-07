//! Aliases: a definition naming another as `alias` inherits every section it
//! leaves out (`connect`, `api`, `identify`, and `icon_url`,
//! `scope_descriptions` and `hooks` when it has none), from its parent,
//! resolved first, so chains work. An alias that inherits `connect` uses its
//! parent's OAuth app, so its provider secrets are the parent's, stored under
//! the parent's ID.

use super::build::Problem;
use crate::model::ProviderId;
use crate::provider_def::ProviderDef;

/// A definition with its alias sections filled in, and the provider whose
/// secrets it uses.
pub(crate) struct Resolved {
    pub(crate) def: ProviderDef,
    /// The nearest definition on the alias chain, `def` first, with a
    /// `connect` of its own.
    pub(crate) app_owner: ProviderId,
}

fn problem(def: &ProviderDef, at: &str, problem: String) -> Problem {
    Problem {
        provider: def.id.0.clone(),
        at: at.to_owned(),
        problem,
    }
}

/// `def`, then its alias parent, then that one's, to the end of the chain.
fn chain<'a>(
    def: &'a ProviderDef,
    all: &'a [ProviderDef],
) -> Result<Vec<&'a ProviderDef>, Problem> {
    let mut chain = vec![def];
    let mut cur = def;
    while let Some(parent) = &cur.alias {
        if chain.iter().any(|d| &d.id == parent) {
            let ids: Vec<&str> = chain
                .iter()
                .map(|d| d.id.0.as_str())
                .chain(std::iter::once(parent.0.as_str()))
                .collect();
            return Err(problem(
                def,
                "alias",
                format!("alias cycle {}", ids.join(" -> ")),
            ));
        }
        let via = if cur.id == def.id {
            String::new()
        } else {
            format!(" (through {})", cur.id.0)
        };
        cur = all.iter().find(|d| &d.id == parent).ok_or_else(|| {
            problem(
                def,
                "alias",
                format!("`{}` names no definition{via}", parent.0),
            )
        })?;
        chain.push(cur);
    }
    Ok(chain)
}

/// Resolves `def` against every definition in the catalog (`def` may be
/// among them). Refuses an alias to an unknown provider, an alias cycle,
/// and a definition missing `connect`, `api` or `identify` with no alias to
/// inherit it from.
pub(crate) fn resolve(def: &ProviderDef, all: &[ProviderDef]) -> Result<Resolved, Vec<Problem>> {
    let chain = chain(def, all).map_err(|p| vec![p])?;
    let mut out = def.clone();
    for parent in chain.iter().skip(1) {
        out.connect = out.connect.or_else(|| parent.connect.clone());
        out.api = out.api.or_else(|| parent.api.clone());
        out.identify = out.identify.or_else(|| parent.identify.clone());
        out.icon_url = out.icon_url.or_else(|| parent.icon_url.clone());
        if out.scope_descriptions.is_empty() {
            out.scope_descriptions = parent.scope_descriptions.clone();
        }
        if out.hooks.is_empty() {
            out.hooks = parent.hooks.clone();
        }
    }
    let missing: Vec<Problem> = [
        ("connect", out.connect.is_none()),
        ("api", out.api.is_none()),
        ("identify", out.identify.is_none()),
    ]
    .into_iter()
    .filter(|(_, absent)| *absent)
    .map(|(section, _)| {
        problem(
            def,
            section,
            format!("no {section} and no alias to inherit it from"),
        )
    })
    .collect();
    if !missing.is_empty() {
        return Err(missing);
    }
    let app_owner = chain
        .iter()
        .find(|d| d.connect.is_some())
        .map_or_else(|| def.id.clone(), |d| d.id.clone());
    Ok(Resolved {
        def: out,
        app_owner,
    })
}
