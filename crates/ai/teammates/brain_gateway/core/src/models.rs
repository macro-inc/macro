//! Providers, the closed model allowlist, and who is calling.

use agent_loop::WireProtocol;
use macro_user_id::user_id::MacroUserIdStr;

/// A provider the gateway forwards to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::IntoStaticStr, strum::EnumIter)]
#[strum(serialize_all = "snake_case")]
pub enum Provider {
    /// OpenAI's Responses API.
    Openai,
    /// Google's Gemini API.
    Google,
}

impl Provider {
    /// The provider's name in routed model ids, `ai_usage` and spans.
    pub fn name(self) -> &'static str {
        self.into()
    }

    /// The wire format its answers carry usage in.
    pub fn protocol(self) -> WireProtocol {
        match self {
            Self::Openai => WireProtocol::Responses,
            Self::Google => WireProtocol::Gemini,
        }
    }
}

/// A model on Macro credits. The list is closed: a model is added here, with
/// its `ai_pricing` rows, before a brain can use it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub enum BrainModel {
    /// OpenAI GPT-6.3 Astra.
    Gpt63Astra,
    /// OpenAI GPT-6 Astra.
    Gpt6Astra,
    /// OpenAI GPT-6.2 Sol.
    Gpt62Sol,
    /// OpenAI GPT-6.1 Terra.
    Gpt61Terra,
    /// OpenAI GPT-6 Luna.
    Gpt6Luna,
    /// Google Gemini 4 Hydrogen, on Macro's shared Gemini key.
    Gemini4Hydrogen,
    /// Google Gemini 4 Neon, on the dedicated Gemini 4 key, only where that
    /// catalog is on.
    Gemini4Neon,
}

impl BrainModel {
    /// The provider that serves it.
    pub fn provider(self) -> Provider {
        match self {
            Self::Gpt63Astra
            | Self::Gpt6Astra
            | Self::Gpt62Sol
            | Self::Gpt61Terra
            | Self::Gpt6Luna => Provider::Openai,
            Self::Gemini4Hydrogen | Self::Gemini4Neon => Provider::Google,
        }
    }

    /// The id the provider's API takes, and its `ai_pricing` row's base.
    pub fn wire_id(self) -> &'static str {
        match self {
            Self::Gpt63Astra => "gpt-6.3-astra",
            Self::Gpt6Astra => "gpt-6-astra",
            Self::Gpt62Sol => "gpt-6.2-sol",
            Self::Gpt61Terra => "gpt-6.1-terra",
            Self::Gpt6Luna => "gpt-6-luna",
            Self::Gemini4Hydrogen => "gemini-4-hydrogen",
            Self::Gemini4Neon => "gemini-4-neon",
        }
    }

    /// Whether its thoughts and its provider's error text stay inside
    /// Macro, as the product's own Gemini 4 Neon path keeps them.
    pub fn keeps_thoughts_private(self) -> bool {
        match self {
            Self::Gemini4Neon => true,
            Self::Gpt63Astra
            | Self::Gpt6Astra
            | Self::Gpt62Sol
            | Self::Gpt61Terra
            | Self::Gpt6Luna
            | Self::Gemini4Hydrogen => false,
        }
    }

    /// The provider-qualified id (`openai/gpt-6.2-sol`), as `crates/ai/primitives/agent_loop`
    /// Whether audio sent inline bills at its text input rate, so the token
    /// meter prices it right. Hydrogen's does; a model whose audio rate is
    /// another, or unknown, is refused audio.
    pub fn bills_audio_as_text(self) -> bool {
        match self {
            Self::Gemini4Hydrogen => true,
            Self::Gpt63Astra
            | Self::Gpt6Astra
            | Self::Gpt62Sol
            | Self::Gpt61Terra
            | Self::Gpt6Luna
            | Self::Gemini4Neon => false,
        }
    }

    /// prices it.
    pub fn routed_id(self) -> String {
        format!("{}/{}", self.provider().name(), self.wire_id())
    }

    /// The model of `provider` its API calls `wire_id`.
    pub fn parse(provider: Provider, wire_id: &str) -> Option<Self> {
        <Self as strum::IntoEnumIterator>::iter()
            .find(|model| model.provider() == provider && model.wire_id() == wire_id)
    }
}

/// An agent teammate whose brain may spend Macro credits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrainCaller {
    /// The agent account; its usage is kept per agent.
    pub agent: MacroUserIdStr<'static>,
    /// Who its model calls are billed to, as their own AI usage: its creator,
    /// or its team's owner when the creator's account is gone.
    pub payer: MacroUserIdStr<'static>,
    /// The agent's team.
    pub team_id: uuid::Uuid,
    /// An opaque id for the agent, safe to put on spans.
    pub telemetry_id: String,
}
