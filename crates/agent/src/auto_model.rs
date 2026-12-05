//! The model picker's Auto entry and the model its turns run on.

/// Picker entry that lets Macro choose the model. Turns run on
/// [`AUTO_TARGET`]; [`resolve`] maps it before routing.
pub const AUTO_MODEL: &str = "auto";

/// The model an [`AUTO_MODEL`] turn runs on.
const AUTO_TARGET: &str = "google/gemini-4-hydrogen";

/// The routable id a turn runs on: [`AUTO_MODEL`] becomes its target, every
/// other id is already routable.
#[must_use]
pub fn resolve(id: &str) -> &str {
    if id == AUTO_MODEL { AUTO_TARGET } else { id }
}
