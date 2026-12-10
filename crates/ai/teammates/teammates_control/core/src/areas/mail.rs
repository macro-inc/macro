//! The `mail` area: agent teammates' mailboxes at the mail provider, whose
//! one account serves every environment. email_service runs it (it holds the
//! provider key and `agent_mailbox`), behind its internal gRPC API's
//! `MailAdmin`; the harness forwards these commands there. The commands are
//! `agent_mailbox`'s, as each area's are its owning crate's.

pub use agent_mailbox_core::admin::{
    MailCommand, MailCommandKind, MailOutcome, MailboxOwnership, MailboxView, NewestMail,
};
