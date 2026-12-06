//! Connections' domain: a customer's connections and users, the catalog
//! ([`catalog`]), the OAuth flow ([`oauth`]) and the connect funnel
//! ([`funnel`]).

pub mod catalog;
pub mod funnel;
mod models;
pub mod oauth;
mod ports;
mod service;
mod trace;

pub use models::{
    ApiLeg, AppConnectionsSummary, Connection, ConnectionPosition, ConnectionStatus,
    ConnectionsFilter, ConnectionsPage, ConnectionsSummary, Envelope, GrantData, ListedConnection,
    ListedUser, MIN_REFRESH_TOKEN_LIFETIME, REAUTH_REPLACED_BY_NEW_CONSENT, REAUTH_VENDOR_REJECTED,
    REFRESH_TOKEN_LEAD, StoredGrant, UserPosition, UsersPage, refresh_by,
};
pub use ports::{Customers, GrantCipher, Repository};
pub use service::ConnectionsService;
