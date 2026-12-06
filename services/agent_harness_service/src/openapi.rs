#![allow(unused)]

mod api;
mod config;
#[cfg(test)]
mod test_spans;
mod voice_gateway;
/// Only the route modules the API document names, not the control plane.
mod computers {
    pub(crate) mod claude;
    pub(crate) mod events;
    pub(crate) mod harnessd;
    pub(crate) mod next_wake;
    pub(crate) mod screen;
}

use utoipa::OpenApi;

fn main() {
    println!(
        "{}",
        api::swagger::ApiDoc::openapi().to_pretty_json().unwrap()
    );
}
