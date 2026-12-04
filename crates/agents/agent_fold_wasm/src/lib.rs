//! The browser build of the agent transcript fold.
//! Wasm-pack uses `--out-name agent_fold` and links the inbound layer's
//! wasm-bindgen exports through this re-export.

#[cfg(target_arch = "wasm32")]
pub use agent_fold_inbound::wasm::*;
