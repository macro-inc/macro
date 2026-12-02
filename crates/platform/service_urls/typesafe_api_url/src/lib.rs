//! `TypesafeApiUrl`: typeSafe API base, which serves the Jev decision models. TypeSafe's

service_url::service_url! {
    /// TypeSafe API base, which serves the Jev decision models. TypeSafe's
    /// host in every environment; override it to run against the model
    /// stand-in of `crates/testing/email_e2e`, or a local stack's. Read by
    /// `email_focus_worker`, `agent_harness_service` and `agent_tools`'s memory
    /// privacy judge; the other services still use `jev_classifier`'s own constant.
    pub struct TypesafeApiUrl {
        local: "https://api.typesafe.ai",
        dev: "https://api.typesafe.ai",
        prod: "https://api.typesafe.ai",
    }
}
