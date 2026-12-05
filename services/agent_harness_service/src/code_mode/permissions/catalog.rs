//! [`MethodCatalog`] over the SDK's generated kind table (`sdk_catalog`):
//! every member a policy can name, with its entity, label, kind and summary.

use agent_code_mode::domain::permissions::{Kind, MethodCatalog, MethodInfo, MethodKey, Target};
use sdk_catalog::{Hint, KindTable, MemberRef};

#[cfg(test)]
mod test;

/// The kind table, as the gate and the permission tools read it.
pub struct KindTableCatalog(pub &'static KindTable);

fn kind(hint: Hint) -> Kind {
    match hint {
        Hint::Read => Kind::Read,
        Hint::Write => Kind::Write,
        Hint::Send => Kind::Send,
        Hint::Delete => Kind::Delete,
    }
}

fn hint(kind: Kind) -> Hint {
    match kind {
        Kind::Read => Hint::Read,
        Kind::Write => Hint::Write,
        Kind::Send => Hint::Send,
        Kind::Delete => Hint::Delete,
    }
}

impl KindTableCatalog {
    /// A member a policy can name, described; `None` for one that makes no
    /// request (a selector) or has no kind.
    fn info(&self, member: MemberRef<'_>) -> Option<MethodInfo> {
        if !member.member.request() {
            return None;
        }
        Some(MethodInfo {
            method: MethodKey(member.key.to_owned()),
            entity: member.entity.to_owned(),
            entity_label: self
                .0
                .entity(member.entity)
                .map_or_else(|| member.entity.to_owned(), |entity| entity.label.clone()),
            kind: kind(member.member.hint()?),
            summary: member.member.summary().unwrap_or_default().to_owned(),
        })
    }
}

impl MethodCatalog for KindTableCatalog {
    fn describe(&self, method: &MethodKey) -> Option<MethodInfo> {
        self.info(self.0.member(method.as_str())?)
    }

    fn entity_label(&self, entity: &str) -> Option<String> {
        self.0.entity(entity).map(|entity| entity.label.clone())
    }

    fn methods(&self, target: &Target) -> Vec<MethodInfo> {
        match target {
            Target::Kind { kind } => self
                .0
                .permission_members()
                .filter(|member| member.member.hint() == Some(hint(*kind)))
                .filter_map(|member| self.info(member))
                .collect(),
            Target::EntityKind { entity, kind } => self
                .0
                .members_by(entity, hint(*kind))
                .into_iter()
                .filter_map(|member| self.info(member))
                .collect(),
            Target::Method { method } => self.describe(method).into_iter().collect(),
        }
    }
}
