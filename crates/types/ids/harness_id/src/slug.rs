//! The runtime slug an agent stores (`agent_configs.harness`) and each of
//! its sessions is stamped with (`agent_sessions.harness`).

#[cfg(test)]
mod test;

/// A parsed runtime slug.
///
/// First-party runtimes are a closed set of exact spellings. Every other
/// non-blank slug names a runtime its operator hosts and dials in with: an
/// agent created through the API with its own slug (`opencode`, `openclaw`),
/// or a session of a bot with no agent row, stamped with its deployment's
/// configured slug. Those are [`Self::SelfHosted`] by construction, not by a
/// fallback arm, and a blank slug is an error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HarnessSlug {
    /// `cursor`: a Cursor cloud agent.
    Cursor,
    /// `codex-cloud`: a Codex cloud conversation.
    CodexCloud,
    /// `in-memory`: Macro's in-process agent, as agents store it.
    InMemory,
    /// `macro-inmem`: Macro's in-process agent, as the in-memory bot's
    /// sessions are stamped.
    MacroInMemory,
    /// `macrod`: a registered harness; the agent's `harness_id` names it.
    Macrod,
    /// Any other slug: a runtime its operator hosts and dials in with.
    SelfHosted(SelfHostedHarnessName),
}

/// The name of a self-hosted runtime: non-blank and not a first-party slug.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelfHostedHarnessName(String);

impl SelfHostedHarnessName {
    /// The name as stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A stored runtime slug that names no runtime.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("blank harness slug {value:?}")]
pub struct HarnessSlugParseError {
    value: String,
}

impl HarnessSlug {
    /// Parse a stored slug.
    pub fn parse(value: &str) -> Result<Self, HarnessSlugParseError> {
        Ok(match value {
            "cursor" => Self::Cursor,
            "codex-cloud" => Self::CodexCloud,
            "in-memory" => Self::InMemory,
            "macro-inmem" => Self::MacroInMemory,
            crate::MACROD_HARNESS_SLUG => Self::Macrod,
            blank if blank.trim().is_empty() => {
                return Err(HarnessSlugParseError {
                    value: blank.to_owned(),
                });
            }
            name => Self::SelfHosted(SelfHostedHarnessName(name.to_owned())),
        })
    }

    /// The slug as stored.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Cursor => "cursor",
            Self::CodexCloud => "codex-cloud",
            Self::InMemory => "in-memory",
            Self::MacroInMemory => "macro-inmem",
            Self::Macrod => crate::MACROD_HARNESS_SLUG,
            Self::SelfHosted(name) => name.as_str(),
        }
    }
}

impl std::str::FromStr for HarnessSlug {
    type Err = HarnessSlugParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl std::fmt::Display for HarnessSlug {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
