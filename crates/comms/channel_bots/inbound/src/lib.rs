#![deny(missing_docs)]
//! Part of `channel_bots`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//!
//! Inbound adapters for channel bot triggers.

mod bot_trigger_router;

pub use bot_trigger_router::BotTriggerRouter;
