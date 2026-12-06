//! The `UserTokens` contract.

use connector_core::model::MacroUserId;
use connector_core::ports::outbound::UserTokens;

/// `valid` names `user`; empty, garbage and altered tokens are refused.
pub fn user_tokens<U: UserTokens + ?Sized>(tokens: &U, valid: &str, user: &MacroUserId) {
    let _ = (tokens, valid, user);
    todo!("contracts::user_tokens")
}
