//! Scopes and bindings (Γ), and pending bindings (K-PENDING).

use std::collections::HashMap;

use crate::diagnostic::Span;
use crate::kinds::Kind;

/// An index into the function table.
pub(super) type FnId = usize;

/// An index into the binding table.
pub(super) type BindingId = usize;

/// Where and how a pending binding's kind was decided, for E-KIND messages.
#[derive(Clone, Debug)]
pub(super) struct Decision {
    pub at: Span,
    /// E.g. "where `{ id, name }` was pushed".
    pub how: String,
}

/// What a name holds.
#[derive(Clone, Debug)]
pub(super) enum Slot {
    /// A value of a fixed kind.
    Value {
        kind: Kind,
        /// Set when the kind was decided by a first use (K-PENDING).
        decided: Option<Decision>,
    },
    /// An empty array or nullish start whose kind the first use decides.
    Pending { start: Kind },
    /// A binding whose initializer was refused; uses are not reported again.
    Poisoned,
    /// A named function or `const` arrow (K-FN).
    Function(FnId),
    /// `module` (K-CTX).
    Module,
}

/// One declared name.
#[derive(Clone, Debug)]
pub(super) struct Binding {
    pub declared: Span,
    pub mutable: bool,
    pub slot: Slot,
}

/// The stack of block scopes and every binding ever declared.
#[derive(Default)]
pub(super) struct Scopes {
    frames: Vec<HashMap<String, BindingId>>,
    bindings: Vec<Binding>,
}

impl Scopes {
    pub fn push(&mut self) {
        self.frames.push(HashMap::new());
    }

    pub fn pop(&mut self) {
        self.frames.pop();
    }

    /// Declares a name in the innermost scope.
    pub fn declare(&mut self, name: &str, declared: Span, mutable: bool, slot: Slot) -> BindingId {
        let id = self.bindings.len();
        self.bindings.push(Binding {
            declared,
            mutable,
            slot,
        });

        if let Some(frame) = self.frames.last_mut() {
            frame.insert(name.to_string(), id);
        }

        id
    }

    /// The binding a name resolves to, innermost first.
    pub fn resolve(&self, name: &str) -> Option<BindingId> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.get(name).copied())
    }

    pub fn get(&self, id: BindingId) -> Option<&Binding> {
        self.bindings.get(id)
    }

    pub fn set_slot(&mut self, id: BindingId, slot: Slot) {
        if let Some(binding) = self.bindings.get_mut(id) {
            binding.slot = slot;
        }
    }
}
