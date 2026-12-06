//! Connect's own MCP servers for apps whose connector is an API (Google
//! Drive, Tasks, Meet, Forms, YouTube, Slack, Autodesk, HighLevel), and the
//! Slack App Homes their tool calls update.

#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "outbound")]
pub mod outbound;
#[cfg(feature = "test-support")]
pub mod test_support;
