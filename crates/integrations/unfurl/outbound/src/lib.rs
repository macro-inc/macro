#![deny(missing_docs)]
//! Part of `unfurl`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters that the domain drives.

mod http_safety;
mod reqwest_fetcher;
mod resolver;

pub use reqwest_fetcher::ReqwestUnfurlFetcher;
