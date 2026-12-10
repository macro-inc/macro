//! Part of `search_service`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub mod adapters;
pub mod agent_session;
pub mod content_index;
pub mod email_correspondents;
pub mod email_search;
pub mod operator_names;
pub mod people_names;
pub mod term_matching;
