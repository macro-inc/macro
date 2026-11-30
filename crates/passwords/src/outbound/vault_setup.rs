//! Vault setup adapters.
mod openbao;
pub use openbao::OpenBaoVaultSetup;

#[cfg(test)]
mod none;
#[cfg(test)]
pub use none::NoVaultSetup;
