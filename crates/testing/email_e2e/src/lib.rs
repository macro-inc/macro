//! End-to-end tests of email: the real `email_service` and `pubsub_workers`
//! binaries running against the Gmail and Outlook emulators, driven the way
//! a user and a provider drive them.
//!
//! A scenario starts a [`Stack`], creates a [`User`], links an [`Inbox`] and
//! then acts on both sides: at the provider through the inbox's provider
//! methods or the emulators themselves ([`Stack::gmail`],
//! [`Stack::outlook`]), and in Macro through the email API. It observes the
//! outcome the same way, waiting with the inbox's `wait_for_*` methods or
//! [`eventually`]. `AGENTS.md` shows how to write one.
#![deny(missing_docs)]

mod api;
mod aws;
mod calendar;
mod email_tools;
pub mod events;
mod evidence;
mod focus;
mod host;
mod imap;
mod inbox;
mod infra;
mod lambda;
mod macro_services;
mod process;
mod provider_catalog;
mod recording_proxy;
mod sign_in;
mod stack;
mod stack_server;
mod tls;
mod user;
mod wait;

pub use api::ApiResponse;
pub use aws::StoredObject;
pub use calendar::Calendar;
/// Dates and times, for calendar scenarios.
pub use chrono;
pub use email_tools::EmailTools;
pub use focus::{FocusClassifier, ModelRequest};
/// The Gmail emulator's own API, for what the inbox methods do not cover.
pub use gmail_emulator;
pub use host::raise_open_file_limit;
pub use imap::ImapLab;
pub use inbox::{Inbox, Mail, MailAttachment, Provider, ProviderMessage};
pub use macro_services::{GatewayMessage, HeldRequest, ServiceRequest};
/// The Outlook emulator's own API, for what the inbox methods do not cover.
pub use outlook_emulator;
/// The Redis client [`Stack::redis`] answers with.
pub use redis;
/// The error type every harness method returns.
pub use rootcause::Report;
pub use sign_in::{finish_sign_in_path, sign_in_completion_digest};
pub use stack::{CalendarSignal, Stack, StackOptions};
pub use stack_server::serve_stacks;
pub use user::User;
pub use wait::{DEFAULT_TIMEOUT, eventually};
