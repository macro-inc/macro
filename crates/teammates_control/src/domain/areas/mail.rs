//! The `mail` area: agent teammates' mailboxes at the mail provider, whose
//! one account serves every environment. email_service runs it (it holds the
//! provider key and `agent_mailbox`), at `POST /internal/admin/mail`; the
//! harness forwards these commands there. The commands are
//! `agent_mailbox`'s, as each area's are its owning crate's.

pub use agent_mailbox::domain::admin::{
    MAIL_ADMIN_PATH, MailAdminRefusal, MailCommand, MailCommandKind, MailOutcome, MailboxOwnership,
    MailboxView, NewestMail,
};
