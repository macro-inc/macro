//! The service suites, generic over the implementation under test.
//!
//! Each suite is a module of cases: `pub async fn case(imp: &dyn
//! Implementation)` (or a plain `fn` for the proptest cases, which run
//! their own runtime). A case builds its [`World`](crate::World)s with
//! `imp`, drives them only through the five inbound traits (and
//! [`ClientMetadata`](crate::world::ClientMetadata)), and observes through
//! the environment's fakes. No case names an implementation.
//!
//! A suite's macro expands every case into a test for one implementation,
//! at the call site: `flows_suite!(InProcess)` defines one `#[tokio::test]`
//! (or `#[test]`) per case, named as the case, each building the factory
//! anew from the expression given. [`service_suites!`](crate::service_suites)
//! expands every suite, each in its own module. The calling crate needs
//! `tokio` with `macros` and `rt-multi-thread`.
//!
//! A new case is a `pub fn` in its suite's module and a line in its suite's
//! macro below; `test.rs` fails if the two lists differ.

pub mod caller;
pub mod concurrency;
pub mod definitions;
pub mod flows;
pub mod housekeeping;
pub mod live_definitions;
pub mod live_urls;
pub mod properties;
pub mod security;
pub mod urls;

#[cfg(test)]
mod test;

/// Expands the cases listed into tests of the implementation `$imp`
/// builds. Each entry is a case's test attributes, then `async name` or
/// `fn name`.
#[doc(hidden)]
#[macro_export]
macro_rules! __suite_cases {
    ($imp:expr; $suite:ident; $($(#[$attr:meta])+ $kind:ident $name:ident,)*) => {
        $($crate::__suite_case!($imp; $suite; [$(#[$attr])+] $kind $name);)*
    };
}

/// One case of [`__suite_cases`].
#[doc(hidden)]
#[macro_export]
macro_rules! __suite_case {
    ($imp:expr; $suite:ident; [$(#[$attr:meta])+] async $name:ident) => {
        $(#[$attr])+
        async fn $name() {
            $crate::suites::$suite::$name(&$imp).await;
        }
    };
    ($imp:expr; $suite:ident; [$(#[$attr:meta])+] fn $name:ident) => {
        $(#[$attr])+
        fn $name() {
            $crate::suites::$suite::$name(&$imp);
        }
    };
}

/// Every suite for the implementation `$imp` builds, each in a module named
/// for its suite. `$imp` is evaluated once per test.
#[macro_export]
macro_rules! service_suites {
    ($imp:expr) => {
        fn __connector_testkit_implementation() -> impl $crate::world::Implementation {
            $imp
        }
        mod flows {
            $crate::flows_suite!(super::__connector_testkit_implementation());
        }
        mod caller {
            $crate::caller_suite!(super::__connector_testkit_implementation());
        }
        mod security {
            $crate::security_suite!(super::__connector_testkit_implementation());
        }
        mod concurrency {
            $crate::concurrency_suite!(super::__connector_testkit_implementation());
        }
        mod properties {
            $crate::properties_suite!(super::__connector_testkit_implementation());
        }
        mod housekeeping {
            $crate::housekeeping_suite!(super::__connector_testkit_implementation());
        }
        mod urls {
            $crate::urls_suite!(super::__connector_testkit_implementation());
        }
        mod definitions {
            $crate::definitions_suite!(super::__connector_testkit_implementation());
        }
        mod live_definitions {
            $crate::live_definitions_suite!(super::__connector_testkit_implementation());
        }
        mod live_urls {
            $crate::live_urls_suite!(super::__connector_testkit_implementation());
        }
    };
}

/// Flows: every auth mode's journey, sessions, errors, scopes, MCP clients. One test per case of [`flows`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! flows_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; flows;
            #[tokio::test] async journey_for_oauth_code,
            #[tokio::test] async journey_for_oauth_pkce_rotating,
            #[tokio::test] async journey_for_shop_scoped,
            #[tokio::test] async journey_for_nested_token,
            #[tokio::test] async journey_for_app_install,
            #[tokio::test] async journey_for_api_key,
            #[tokio::test] async journey_for_basic,
            #[tokio::test] async journey_for_client_credentials,
            #[tokio::test] async journey_for_mcp_cimd,
            #[tokio::test] async journey_for_mcp_dcr,
            #[tokio::test] async journey_for_mcp_catalog,
            #[tokio::test] async journey_for_oauth_alias,
            #[tokio::test] async connect_publishes_connected_once_with_what_the_session_reports,
            #[tokio::test] async providers_lists_every_installed_catalog_app_and_nothing_else,
            #[tokio::test] async providers_reports_a_catalog_mcp_server_with_kind_mcp,
            #[tokio::test] async an_mcp_providers_root_path_is_its_mcp_endpoint,
            #[tokio::test] async a_stateful_mcp_server_connects_and_its_session_id_passes_through_the_proxy,
            #[tokio::test] async disconnect_reports_whether_the_grant_was_revoked_upstream,
            #[tokio::test] async a_credential_that_wont_open_means_reauth_and_tells_macro,
            #[tokio::test] async an_mcp_server_that_names_the_account_gives_each_account_its_connection,
            #[tokio::test] async the_proxy_rate_limits_each_connection_and_each_user,
            #[tokio::test] async an_alias_connects_with_its_parents_oauth_app_and_is_its_own_provider,
            #[tokio::test] async an_alias_calls_go_under_its_own_base_url,
            #[tokio::test] async declined_consent_fails_the_session_and_lands_with_only_the_session_id,
            #[tokio::test] async an_expired_session_refuses_the_page_and_reports_expired,
            #[tokio::test] async a_finished_session_refuses_its_page_and_a_replayed_callback,
            #[tokio::test] async another_user_cannot_read_a_session,
            #[tokio::test] async begin_refuses_a_callback_url_off_the_registered_origins,
            #[tokio::test] async begin_for_an_unknown_provider_is_not_found,
            #[tokio::test] async a_401_on_a_live_call_refreshes_once_and_retries_once,
            #[tokio::test] async a_401_that_survives_a_good_refresh_is_the_vendors_answer_not_reauth,
            #[tokio::test] async an_mcp_delete_refused_with_a_good_token_leaves_the_connection_alone,
            #[tokio::test] async a_refresh_refused_with_invalid_grant_means_reauth_and_tells_macro,
            #[tokio::test] async a_refresh_refused_with_invalid_client_is_unavailable_and_changes_nothing,
            #[tokio::test] async a_vendor_that_refuses_connections_is_unavailable_and_changes_nothing,
            #[tokio::test] async a_refresh_during_an_outage_is_unavailable_not_reauth,
            #[tokio::test] async a_provider_503_on_a_call_is_its_answer_passed_through,
            #[tokio::test] async a_429_is_rate_limited_with_its_retry_after,
            #[tokio::test] async slack_ok_false_errors_are_read_from_the_body,
            #[tokio::test] async a_google_403_rate_limit_exceeded_is_rate_limited_not_reauth,
            #[tokio::test] async insufficient_scope_is_missing_scope_with_the_challenged_scopes,
            #[tokio::test(start_paused = true)] async a_stalled_body_still_returns_the_head_then_streams,
            #[tokio::test] async a_body_that_breaks_mid_stream_reaches_the_caller_broken,
            #[tokio::test] async a_grant_made_on_a_retired_client_refreshes_with_that_client,
            #[tokio::test] async mcp_cimd_uses_the_metadata_document_url_as_client_id,
            #[tokio::test] async mcp_dcr_registers_once_and_a_second_user_reuses_the_client,
            #[tokio::test] async a_typed_api_key_identify_rejects_never_becomes_a_connection,
            #[tokio::test] async the_scopes_the_user_granted_are_stored_not_the_ones_asked_for,
            #[tokio::test] async the_callers_scopes_reach_the_vendor_exactly,
            #[tokio::test] async a_scope_with_a_space_is_refused_at_begin,
        }
    };
}

/// Security: canaries, isolation between users, the proxy's host lock, forged callbacks. One test per case of [`security`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! security_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; security;
            #[tokio::test] async no_canary_leaves_the_core_in_any_mode,
            #[tokio::test] async sealed_rows_hold_no_plaintext_secret,
            #[tokio::test] async macros_callback_carries_only_the_session_id_and_a_confirm_code,
            #[tokio::test] async another_users_connection_is_not_found_and_reaches_no_vendor,
            #[tokio::test] async the_callers_macro_token_never_reaches_a_vendor,
            #[tokio::test] async an_absolute_url_to_a_host_outside_allowed_hosts_is_invalid_with_nothing_sent,
            #[tokio::test] async a_provider_without_allowed_hosts_refuses_every_absolute_url_off_its_base_host,
            #[tokio::test] async an_absolute_url_on_an_allowed_host_goes_there,
            #[tokio::test] async dot_segments_are_refused_raw_or_encoded,
            #[tokio::test] async other_schemes_userinfo_ports_and_ip_literals_are_refused,
            #[tokio::test] async a_host_header_does_not_change_the_destination,
            #[tokio::test] async hop_by_hop_headers_are_stripped_and_others_pass_through,
            #[tokio::test] async a_pasted_mcp_url_that_isnt_a_public_https_server_is_refused_at_begin,
            #[tokio::test] async a_callback_with_a_forged_state_is_refused_before_any_exchange,
            #[tokio::test] async an_mcp_callback_with_another_issuer_is_refused_before_any_exchange,
            #[tokio::test] async an_installation_id_edited_into_the_callback_is_refused,
            #[tokio::test] async headers_the_connection_header_names_are_stripped_too,
            #[tokio::test] async a_bad_value_in_a_stored_config_is_refused_at_every_call,
            #[tokio::test] async a_second_browser_completing_another_users_link_connects_no_one_until_its_user_confirms,
            #[tokio::test] async confirm_by_another_user_is_not_found,
            #[tokio::test] async a_wrong_confirm_code_is_invalid_and_the_right_one_still_confirms,
            #[tokio::test] async a_used_confirm_code_is_refused_the_second_time,
            #[tokio::test(flavor = "multi_thread", worker_threads = 2)] async two_confirms_at_once_connect_once,
            #[tokio::test] async confirm_before_the_callback_is_not_found,
            #[tokio::test] async confirm_after_the_session_expires_is_not_found,
            #[tokio::test] async the_confirm_code_goes_nowhere_but_macros_landing,
            #[tokio::test] async spans_name_the_connection_provider_and_outcome_never_the_user,
        }
    };
}

/// Caller: the agent, routine and token ID of a verified caller reach the
/// audit through `Proxy::call_as`. One test per case of [`caller`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! caller_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; caller;
            #[tokio::test] async the_audit_names_the_callers_agent_routine_and_token,
        }
    };
}

/// Concurrency: racing calls refresh a rotating grant once; racing MCP connects agree on one client. One test per case of [`concurrency`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! concurrency_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; concurrency;
            #[tokio::test(flavor = "multi_thread", worker_threads = 8)] async concurrent_calls_on_an_expiring_rotating_grant_refresh_exactly_once,
            #[tokio::test(flavor = "multi_thread", worker_threads = 8)] #[ignore = "slow: run with --ignored"] async concurrent_calls_refresh_exactly_once_over_a_thousand_seeds,
            #[tokio::test(flavor = "multi_thread", worker_threads = 8)] async refresh_due_racing_calls_refreshes_exactly_once,
            #[tokio::test(flavor = "multi_thread", worker_threads = 4)] async two_first_mcp_connects_at_once_agree_on_one_client,
        }
    };
}

/// Properties: proptest over paths, hosts, shops, headers and session IDs. One test per case of [`properties`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! properties_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; properties;
            #[test] fn no_path_or_absolute_url_reaches_a_host_outside_the_lock,
            #[test] fn without_allowed_hosts_no_absolute_url_is_sent_and_no_path_leaves_the_base_path,
            #[test] fn no_typed_shop_moves_the_flow_off_its_own_host,
            #[test] fn caller_authorization_and_hop_by_hop_headers_never_reach_the_vendor,
            #[test] fn session_ids_never_repeat_across_begins,
        }
    };
}

/// Housekeeping: `refresh_due` and `expire_sessions`. One test per case of [`housekeeping`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! housekeeping_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; housekeeping;
            #[tokio::test] async refresh_due_refreshes_only_connections_expiring_within_the_horizon,
            #[tokio::test] async refresh_due_refreshes_a_short_lived_token_at_half_its_life,
            #[tokio::test] async refresh_due_takes_at_most_limit_oldest_first_and_counts_them,
            #[tokio::test] async refresh_due_skips_connections_needing_reauth_and_ones_that_never_expire,
            #[tokio::test] async refresh_due_turns_invalid_grant_into_needs_reauth_and_tells_macro,
            #[tokio::test] async refresh_due_keeps_an_idle_rotating_grant_alive_across_many_horizons,
            #[tokio::test] async expire_sessions_marks_only_overdue_pending_sessions,
            #[tokio::test] async an_expired_sessions_page_and_callback_are_refused,
        }
    };
}

/// URL goldens on every public host. One test per case of [`urls`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! urls_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; urls;
            #[tokio::test] async own_client_authorize_urls_carry_the_exact_callback_and_client_id_on_every_host,
            #[tokio::test] async cimd_authorize_urls_carry_the_exact_metadata_document_url_on_every_host,
            #[tokio::test] async the_hosted_page_is_connect_and_the_session_id_on_every_host,
            #[tokio::test] async the_client_metadata_document_is_byte_identical_on_every_host,
            #[tokio::test] async a_callback_without_state_never_exchanges_a_code,
            #[tokio::test] async a_marketplace_install_callback_shows_the_installed_page,
            #[tokio::test] async dev_sends_the_legacy_callback_for_the_apps_that_hold_it_and_its_own_for_the_rest,
            #[tokio::test] async dev_serves_each_host_its_own_client_metadata_document,
        }
    };
}

/// Definition conformance over the testkit's fixture definitions. One test per case of [`definitions`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! definitions_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; definitions;
            #[tokio::test] async fixture_check_capabilities_read_off_each_definition_match_its_vendor,
            #[tokio::test] async every_definition_loads_and_passes_the_journey_against_its_own_vendor,
        }
    };
}

/// Conformance of `connector_defs`'s live definitions. One test per case of [`live_definitions`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! live_definitions_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; live_definitions;
            #[tokio::test] async every_definition_passes_the_journey_against_its_own_vendor,
            #[tokio::test] async every_mcp_definition_connects_to_a_stateful_server,
        }
    };
}

/// URL goldens of `connector_defs`'s live definitions against Connect's. One test per case of [`live_urls`], for the
/// implementation `$imp` builds.
#[macro_export]
macro_rules! live_urls_suite {
    ($imp:expr) => {
        $crate::__suite_cases! { $imp; live_urls;
            #[tokio::test] async authorize_urls_equal_connects_on_every_host,
            #[tokio::test] async the_parts_vendors_hold_equal_connects_on_every_host,
            #[tokio::test] async the_code_exchange_repeats_the_redirect_uri_on_every_host,
            #[tokio::test] async each_host_serves_connects_client_metadata_document,
            #[tokio::test] async dev_serves_both_hosts_their_own_client_metadata_document,
        }
    };
}
