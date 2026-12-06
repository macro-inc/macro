//! Customer accounts, their keys, and the usage they are counted by. Every
//! item keeps the path it had before the split (`connect_accounts::domain::*`):
//! `connect_store` implements `AccountRepository` from here.

mod models;
mod ports;
pub mod service;
mod validation;

pub use models::*;
pub use ports::*;
pub use service::{AccountsService, IpLimiter, ResendError, SignedUpAccount, Signup, SignupError};
pub use validation::*;

#[cfg(test)]
mod test;
