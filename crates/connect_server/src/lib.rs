//! Macro Connect's composition root: config, the router composed from each
//! context's, the OpenAPI document, serving, the CLI subcommands, the vendor
//! mocks for local runs, and the whole-app tests.

pub mod cli;
pub mod config;
pub mod openapi;
pub mod outbound;
pub mod router;
pub mod run;
pub mod vendor_mocks;

#[cfg(test)]
mod accounts_test;
#[cfg(test)]
mod admin_test;
#[cfg(test)]
mod api_connector_test;
#[cfg(test)]
mod conformance_test;
#[cfg(test)]
mod funnel_test;
#[cfg(test)]
mod fuzz_test;
#[cfg(test)]
mod gateway_test;
#[cfg(test)]
mod load_test;
#[cfg(test)]
mod oauth_test;
#[cfg(test)]
mod pages_test;
#[cfg(test)]
mod signup_test;
#[cfg(test)]
mod slack_home_test;
#[cfg(test)]
mod test;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod vendor_mock_test;
