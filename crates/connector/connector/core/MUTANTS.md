# connector_core mutants

`cargo mutants` (cargo-mutants 27.1.0, `nix shell nixpkgs#cargo-mutants`) on
`connector_core`, one run per part, each against the core's unit tests. Every
survivor is listed with the test that kills it now, or a one-line reason. Per
the project owner's 2026-12-06 order the runs were stopped where they stood and not re-run
after the kill tests or review 1's fixes, so a "killed by" line is the test's
claim, not a second run's verdict, except where the gap run (last section)
re-tested it: every survivor in `catalog/template.rs`, `catalog/identify.rs`,
`mcp.rs` and `mcp/*`. No survivor is open.

| Part | Mutants | Caught | Missed | Unviable | Timeout | Run |
|---|---|---|---|---|---|---|
| service + conventions | 163 | 105 | 22 (19 killed since, 3 equivalent) | 36 | 0 | complete, at 636c321905 |
| catalog | 897 | 681 | 131 (117 killed since, 12 equivalent, 2 gone, 0 open) | 78 | 7 | complete, at 5dadc3f2f7 |
| mcp | 162 of 232 | 114 | 11 (all killed since) | 37 | 0 | stopped; superseded by the gap run |
| gap run: template + identify + all mcp | 354 | 248 | 42 (39 killed, verified; 3 with a reason, 0 open) | 64 | 0 | complete, at ca5c038c44 (`mcp/oauth.rs`, `parts.rs`, `server_url.rs` included) |

To re-run one part: `cargo mutants -p connector_core -f 'crates/connector/connector/core/src/<part>*' --test-package connector_core`
(never `--in-place` in a shared worktree).

## service

`cargo mutants -p connector_core -f 'crates/connector/connector/core/src/service.rs' -f 'crates/connector/connector/core/src/service/*.rs' -f 'crates/connector/connector/core/src/conventions.rs' -e '**/test.rs' -e '**/testing.rs' --test-package connector_core` (cargo-mutants 27.1.0, on connector-pipelines at 636c321905): 163 mutants / 105 caught / 22 missed / 36 unviable / 0 timeout. The 10 `conventions.rs` mutants were all caught. Re-test of the 22 survivors with the new tests (`--iterate`): 19 caught, 3 missed (equivalent, below). Line numbers are from the 636c321905 code. The tests are in 733735492c. A re-run on the code after review 1's fix (5f3be7bec2) was stopped early on order: 7 caught, 0 missed.

- service.rs:138 `error_kind` -> `""`: killed by `service::test::error_kinds_name_the_variant_never_the_message`.
- service.rs:138 `error_kind` -> `"xyzzy"`: killed by the same test.
- service/call.rs:271 `want > 0` -> `want >= 0` in `read_if_small`: equivalent. It changes behaviour only when `want == 0` and the length is 0, and reading an empty body hands on an empty body and an empty slice, exactly as not reading it does.
- service/call.rs:277 `>` -> `<` in `read_if_small`: killed by `call::test::a_body_longer_than_its_content_length_is_unavailable`.
- service/call.rs:277 `+` -> `*` in `read_if_small`: killed by the same test.
- service/connect.rs:344 match guard `from_callback` -> `true` in `advance`: killed by `connect::test::a_form_the_method_refuses_is_an_error_and_the_session_stays_pending`.
- service/connect.rs:398 `==` -> `!=` in `complete` (the existing-account lookup): killed by the version assertion added to `connect::test::reconnecting_an_account_keeps_its_connection_and_another_account_gets_its_own` (sealed once, no second swap).
- service/connect.rs:422 `!=` -> `==` in `complete` (reseal when the repo kept another ID): killed by `connect::test::an_account_stored_by_a_racing_connect_is_resealed_for_its_kept_id`.
- service/connect.rs:448 `reseal` -> `Ok(())`: killed by the same test.
- service/connect.rs:488 `failure_reason` -> `"xyzzy".into()`: killed by the exact reason now asserted in `connect::test::a_declined_consent_fails_the_session_and_lands_with_only_the_session`.
- service/connect.rs:503 delete `!` in `with_note`: killed by the `workspace` field assertion in `connect::test::a_typed_key_identify_refuses_is_asked_for_again_with_a_reason` (only the secret field gets the note).
- service/connect.rs:513 `|` -> `^` in `same`: killed by `connect::test::state_comparison_is_exact` (`"ab"` vs `"ba"`).
- service/housekeeping.rs:65 `||` -> `&&` in `expire_sessions`: equivalent. The loop still ends on the first empty round, so the count is the same; it costs one extra empty `overdue` read.
- service/housekeeping.rs:65 `<` -> `==` in `expire_sessions`: killed by `housekeeping::test::expire_sessions_takes_every_batch` (200 sessions).
- service/housekeeping.rs:65 `<` -> `>` in `expire_sessions`: equivalent. It ends on the empty round that `round == 0` catches, with the same count and one extra read.
- service/housekeeping.rs:65 `<` -> `<=` in `expire_sessions`: killed by `housekeeping::test::expire_sessions_takes_every_batch`.
- service/housekeeping.rs:65 `==` -> `!=` in `expire_sessions`: killed by the same test.
- service/housekeeping.rs:87 `<` -> `<=` in `refresh_one`: killed by `housekeeping::test::refresh_due_rechecks_the_row_it_reads` (a row expiring exactly at the horizon isn't due).
- service/housekeeping.rs:88 `||` -> `&&` in `refresh_one`: killed by the same test (a row refreshed meanwhile isn't refreshed again).
- service/metadata.rs:64 delete match arm `(Some(h), Some(p))` in `serves`: killed by `metadata::test::an_origin_with_a_port_is_served_by_host_and_port`.
- service/refresh.rs:83 `version + 1` -> `version - 1` in `refresh`: killed by `call::test::a_401_after_an_early_refresh_refreshes_again_from_the_new_version`.
- service/refresh.rs:83 `version + 1` -> `version * 1` in `refresh`: killed by the same test.

## catalog

Run: cargo-mutants 27.1.0, `-p connector_core -f src/catalog.rs -f 'src/catalog/**' -e '**/test.rs' --test-package connector_core`, on connector-catalog 5dadc3f2f7 (core unit tests only; testkit and connector_defs suites not run per mutant). 897 mutants: 681 caught, 131 missed, 78 unviable, 7 timeout (the 7 timeouts are in the alias cycle loop and the old hand-written WWW-Authenticate parser, since deleted in bbcb9d2eda). Kill tests added in 826c8be794 and 0c62a8ea28 (plus 701215e766, b243178f99); per the project owner's stop order they were not re-verified with a second mutants run. Line numbers are from 5dadc3f2f7.

- `catalog/alias.rs:49:29: replace == with != in chain` — killed by catalog::test::an_alias_through_another_alias_names_the_link_that_breaks
- `catalog/build.rs:152:9: delete match arm ConnectDef::Form{credential:FormCredential::Basic, ..} in shape` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer (basic / signing-secret form under bearer)
- `catalog/build.rs:156:9: delete match arm ConnectDef::Form{credential:FormCredential::SigningSecret, ..} in shape` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer (basic / signing-secret form under bearer)
- `catalog/build.rs:208:9: delete match arm Some(ConnectDef::Oauth2Code{authorize_url, token_url, revoke_url, ..}) in kinds` — killed by catalog::test::a_value_takes_the_shape_of_every_url_it_fills
- `catalog/build.rs:217:9: delete match arm Some(ConnectDef::AppInstall{install_url, token_url, ..}) in kinds` — equivalent: installation_id is forced Numeric just below, the strictest kind, whatever the URLs say
- `catalog/build.rs:222:9: delete match arm Some(ConnectDef::Form{credential:FormCredential::ClientCredentials{token_url}, ..}) in kinds` — killed by catalog::test::a_value_takes_the_shape_of_every_url_it_fills
- `catalog/build.rs:343:20: replace match guard !s.0.is_empty() with true in check_secret_key` — killed by catalog::test::an_empty_provider_key_is_missing
- `catalog/build.rs:370:40: replace == with != in info` — gone: the scope_descriptions merge in info() was removed (review nit 10, b243178f99)
- `catalog/build.rs:427:9: replace && with || in check_common` — killed by catalog::test::every_common_field_is_checked (id chars/length, name, icon_url)
- `catalog/build.rs:431:85: replace == with != in check_common` — killed by catalog::test::every_common_field_is_checked (id chars/length, name, icon_url)
- `catalog/build.rs:442:12: delete ! in check_common` — killed by catalog::test::every_common_field_is_checked (id chars/length, name, icon_url)
- `catalog/build.rs:442:55: replace == with != in check_common` — killed by catalog::test::every_common_field_is_checked (id chars/length, name, icon_url)
- `catalog/build.rs:691:5: replace check_mcp_connect with ()` — killed by catalog::test::an_mcp_oauth_definitions_own_fields_are_checked
- `catalog/build.rs:941:36: replace match guard *secret && !f.secret with false in connect_parts` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer
- `catalog/build.rs:944:36: replace match guard f.config with false in connect_parts` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer
- `catalog/build.rs:955:32: replace match guard k.secret with true in connect_parts` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer
- `catalog/build.rs:956:25: delete match arm [k] in connect_parts` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer
- `catalog/build.rs:1055:17: replace && with || in endpoints` — killed by catalog::test::every_common_field_is_checked (api.mcp_endpoint cases)
- `catalog/build.rs:1056:17: replace && with || in endpoints` — killed by catalog::test::every_common_field_is_checked (api.mcp_endpoint cases)
- `catalog/build.rs:1056:23: replace == with != in endpoints` — killed by catalog::test::every_common_field_is_checked (api.mcp_endpoint cases)
- `catalog/build.rs:1097:54: replace || with && in signer` — killed by catalog::test::every_common_field_is_checked (header template and header name cases)
- `catalog/build.rs:1097:77: replace || with && in signer` — killed by catalog::test::every_common_field_is_checked (header template and header name cases)
- `catalog/build.rs:1104:26: replace match guard !FORBIDDEN_HEADERS[2..].contains(&n.as_str()) with true in signer` — killed by catalog::test::every_common_field_is_checked (header template and header name cases)
- `catalog/build.rs:1122:17: replace || with && in signer` — killed by catalog::test::every_common_field_is_checked (empty query name) / form_fields_must_fit_their_credential_and_the_signer (sigv4 service `S3`)
- `catalog/build.rs:1122:20: delete ! in signer` — killed by catalog::test::every_common_field_is_checked (empty query name) / form_fields_must_fit_their_credential_and_the_signer (sigv4 service `S3`)
- `catalog/build.rs:1124:53: replace || with && in signer` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer (sigv4 service `S3`)
- `catalog/build.rs:1124:75: replace || with && in signer` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer (sigv4 service `S3`)
- `catalog/build.rs:1124:80: replace == with != in signer` — killed by catalog::test::form_fields_must_fit_their_credential_and_the_signer (sigv4 service `S3`)
- `catalog/build.rs:1162:49: replace && with || in identify` — killed by catalog::test::every_common_field_is_checked (identify.request cases)
- `catalog/build.rs:1163:25: replace || with && in identify` — killed by catalog::test::every_common_field_is_checked (identify.request cases)
- `catalog/call.rs:62:13: replace || with && in HostLock::under_base` — equivalent (defence in depth): the URL is built from a filled, pattern-checked host and a checked path starting with `/`, so no input reaches these refusals; kept as belt and braces after filling
- `catalog/call.rs:62:27: replace == with != in HostLock::under_base` — equivalent (defence in depth): the URL is built from a filled, pattern-checked host and a checked path starting with `/`, so no input reaches these refusals; kept as belt and braces after filling
- `catalog/call.rs:65:13: replace || with && in HostLock::under_base` — equivalent (defence in depth): the URL is built from a filled, pattern-checked host and a checked path starting with `/`, so no input reaches these refusals; kept as belt and braces after filling
- `catalog/call.rs:66:13: replace || with && in HostLock::under_base` — equivalent (defence in depth): the URL is built from a filled, pattern-checked host and a checked path starting with `/`, so no input reaches these refusals; kept as belt and braces after filling
- `catalog/call.rs:67:13: replace || with && in HostLock::under_base` — equivalent (defence in depth): the URL is built from a filled, pattern-checked host and a checked path starting with `/`, so no input reaches these refusals; kept as belt and braces after filling
- `catalog/call.rs:81:13: replace || with && in HostLock::overridden` — equivalent: `authority.port()` implies a `:` in the authority, which the next clause refuses anyway
- `catalog/call.rs:93:13: replace || with && in HostLock::overridden` — equivalent (defence in depth): rebuilt from an allowed host name and a checked path, the URL can't carry a port or userinfo
- `catalog/call.rs:94:13: replace || with && in HostLock::overridden` — equivalent (defence in depth): rebuilt from an allowed host name and a checked path, the URL can't carry a port or userinfo
- `catalog/call.rs:104:35: replace && with || in <impl Endpoints for HostLock>::resolve` — equivalent: an http::Uri has an authority if and only if it has a scheme, so `&&` and `||` pick the same branch
- `catalog/call.rs:121:9: delete match arm Credential::ClientCredentials{token:Some((access, _)), ..} in token_of` — killed by catalog::test::every_credential_shape_signs
- `catalog/call.rs:223:9: replace <impl Signer for BasicSigner>::sign -> Result<()> with Ok(())` — killed by catalog::test::every_credential_shape_signs
- `catalog/call.rs:224:13: delete match arm Credential::Basic{username, password} in <impl Signer for BasicSigner>::sign` — killed by catalog::test::every_credential_shape_signs
- `catalog/call.rs:225:13: delete match arm Credential::Key(k) in <impl Signer for BasicSigner>::sign` — killed by catalog::test::every_credential_shape_signs
- `catalog/connect.rs:233:37: replace == with != in OauthCode::redirect` — killed by catalog::test::a_comma_cannot_smuggle_a_scope_into_a_comma_joined_list
- `catalog/github.rs:59:9: replace <impl fmt::Debug for AppKey>::fmt -> fmt::Result with Ok(Default::default())` — killed by catalog::test::an_app_key_never_prints
- `catalog/github.rs:117:13: delete match arm 401 | 403 | 404 in Minter::mint` — code changed (review nit 2, 701215e766): 401 vs 403/404 now split; killed by catalog::test::a_refused_app_jwt_is_unavailable_and_a_gone_installation_is_revoked
- `catalog/hooks.rs:150:13: delete match arm "endpoints" in Hooks::meta` — killed by catalog::test::hooks_for_every_part_are_found_and_applied
- `catalog/hooks.rs:151:13: delete match arm "signer" in Hooks::meta` — killed by catalog::test::hooks_for_every_part_are_found_and_applied
- `catalog/hooks.rs:153:13: delete match arm "refresher" in Hooks::meta` — killed by catalog::test::hooks_for_every_part_are_found_and_applied
- `catalog/hooks.rs:298:40: replace || with && in send_revoke` — killed by catalog::test::revoker_hooks_send_what_their_provider_takes (429/502 Unavailable, 404 Invalid)
- `catalog/hooks.rs:298:50: replace == with != in send_revoke` — killed by catalog::test::revoker_hooks_send_what_their_provider_takes (429/502 Unavailable, 404 Invalid)
- `catalog/hooks.rs:316:5: replace is_json -> bool with true` — killed by catalog::test::hook_classifiers_read_only_what_they_need
- `catalog/hooks.rs:366:13: delete match arm "ratelimited" in <impl Classify for SlackOkFalse>::classify` — killed by catalog::test::hook_classifiers_read_only_what_they_need
- `catalog/hooks.rs:386:9: replace <impl Classify for GoogleRateLimit>::peek -> usize with 1` — killed by catalog::test::hook_classifiers_read_only_what_they_need
- `catalog/hooks.rs:387:55: replace && with || in <impl Classify for GoogleRateLimit>::peek` — killed by catalog::test::hook_classifiers_read_only_what_they_need
- `catalog/hooks.rs:509:9: replace <impl Revoker for GithubRevoke>::revoke -> Result<()> with Ok(())` — killed by catalog::test::revoker_hooks_send_what_their_provider_takes
- `catalog/identify.rs:47:18: replace match guard !(200..300).contains(&s) with false in <impl Identify for PointerIdentify>::identify` — killed by catalog::test::identify_treats_an_answer_outside_2xx_as_unavailable (verified in the gap run below)
- `catalog/oauth.rs:325:40: replace match guard e == "invalid_client" || e == "unauthorized_client" with false in ClientCredentialsGrant::mint` — killed by catalog::test::a_users_own_client_refused_is_their_grant_ending (701215e766)
- `catalog/oauth.rs:325:40: replace match guard e == "invalid_client" || e == "unauthorized_client" with true in ClientCredentialsGrant::mint` — killed by catalog::test::a_users_own_client_refused_is_their_grant_ending (701215e766)
- `catalog/oauth.rs:325:42: replace == with != in ClientCredentialsGrant::mint` — killed by catalog::test::a_users_own_client_refused_is_their_grant_ending (701215e766)
- `catalog/oauth.rs:325:62: replace || with && in ClientCredentialsGrant::mint` — killed by catalog::test::a_users_own_client_refused_is_their_grant_ending (701215e766)
- `catalog/oauth.rs:325:67: replace == with != in ClientCredentialsGrant::mint` — killed by catalog::test::a_users_own_client_refused_is_their_grant_ending (701215e766)
- `catalog.rs:205:40: replace < with <= in DefinitionCatalog::spec` — killed by catalog::test::a_built_spec_is_reused_until_its_ttl_then_rebuilt_from_fresh_secrets
- `catalog.rs:205:40: replace < with == in DefinitionCatalog::spec` — killed by catalog::test::a_built_spec_is_reused_until_its_ttl_then_rebuilt_from_fresh_secrets
- `catalog.rs:205:40: replace < with > in DefinitionCatalog::spec` — killed by catalog::test::a_built_spec_is_reused_until_its_ttl_then_rebuilt_from_fresh_secrets
- `catalog.rs:285:9: replace && with || in same` — killed by catalog::test::secrets_compare_whole_and_scalars_are_never_empty (`same`)
- `catalog.rs:287:42: replace | with & in same` — killed by catalog::test::secrets_compare_whole_and_scalars_are_never_empty (`same`)
- `catalog.rs:287:42: replace | with ^ in same` — killed by catalog::test::secrets_compare_whole_and_scalars_are_never_empty (`same`)
- `catalog.rs:294:29: replace match guard !s.is_empty() with true in scalar` — killed by catalog::test::secrets_compare_whole_and_scalars_are_never_empty (`scalar`)
- `catalog.rs:316:27: replace - with + in days_from_civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:316:27: replace - with / in days_from_civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:320:31: replace / with % in days_from_civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:320:35: replace - with + in days_from_civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:326:64: replace / with % in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:331:20: replace - with + in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:331:33: replace + with * in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:331:33: replace + with - in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:331:48: replace - with + in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:331:48: replace - with / in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:332:38: replace / with % in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:332:42: replace - with + in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:333:23: replace + with - in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:335:19: replace < with <= in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:335:45: replace - with + in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:335:45: replace - with / in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:336:29: replace + with - in civil` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:342:5: replace parse_utc -> Option<u64> with Some(0)` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:342:5: replace parse_utc -> Option<u64> with Some(1)` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:345:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:346:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:347:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:348:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:349:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:350:9: replace || with && in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:21: replace * with + in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:21: replace * with / in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:30: replace + with * in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:30: replace + with - in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:43: replace * with + in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:43: replace * with / in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:50: replace + with * in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:50: replace + with - in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:63: replace * with + in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:63: replace * with / in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:68: replace + with * in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog.rs:356:68: replace + with - in parse_utc` — killed by catalog::test::civil_time_round_trips_through_the_calendar
- `catalog/sigv4.rs:77:36: replace == with != in <impl Signer for Sigv4Signer>::sign` — killed by catalog::test::sigv4_encodes_paths_and_queries_as_aws_does (canonical_path, encode)
- `catalog/sigv4.rs:133:76: replace && with || in encode` — killed by catalog::test::sigv4_encodes_paths_and_queries_as_aws_does (canonical_path, encode)
- `catalog/template.rs:39:45: replace && with || in ValueKind::check` — killed by catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out (verified in the gap run below)
- `catalog/template.rs:44:21: replace && with || in ValueKind::check` — killed by catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out (verified in the gap run below)
- `catalog/template.rs:45:21: replace && with || in ValueKind::check` — killed by catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out (verified in the gap run below)
- `catalog/template.rs:46:21: replace && with || in ValueKind::check` — killed by catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out (verified in the gap run below)
- `catalog/template.rs:50:56: replace && with || in ValueKind::check` — killed by catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out (verified in the gap run below)
- `catalog/template.rs:78:9: replace ValueKind::describe -> &'static str with ""` — killed by catalog::test::a_refused_value_names_the_shape_it_must_have (verified in the gap run below)
- `catalog/template.rs:78:9: replace ValueKind::describe -> &'static str with "xyzzy"` — killed by catalog::test::a_refused_value_names_the_shape_it_must_have (verified in the gap run below)
- `catalog/template.rs:108:5: replace is_name -> bool with true` — killed by catalog::test::names_start_with_a_lowercase_letter (verified in the gap run below)
- `catalog/template.rs:109:9: replace && with || in is_name` — killed by catalog::test::names_start_with_a_lowercase_letter (verified in the gap run below)
- `catalog/template.rs:110:9: replace && with || in is_name` — killed by catalog::test::names_start_with_a_lowercase_letter (verified in the gap run below)
- `catalog/template.rs:130:24: replace || with && in piece` — killed by catalog::test::a_brace_in_a_label_or_segment_is_a_placeholder_that_does_not_fill_it (verified in the gap run below)
- `catalog/template.rs:220:21: replace && with || in PathTemplate::parse` — caught in the gap run (below) by the existing tests (the `api.mcp_endpoint` cases in every_common_field_is_checked); also by catalog::test::literal_path_segments_are_never_empty_or_dot_segments
- `catalog/template.rs:221:21: replace && with || in PathTemplate::parse` — caught in the gap run (below) by the existing tests (the `api.mcp_endpoint` cases in every_common_field_is_checked); also by catalog::test::literal_path_segments_are_never_empty_or_dot_segments
- `catalog/template.rs:222:21: replace && with || in PathTemplate::parse` — caught in the gap run (below) by the existing tests (the `api.mcp_endpoint` cases in every_common_field_is_checked); also by catalog::test::literal_path_segments_are_never_empty_or_dot_segments
- `catalog/template.rs:223:21: replace && with || in PathTemplate::parse` — caught in the gap run (below) by the existing tests (the `api.mcp_endpoint` cases in every_common_field_is_checked); also by catalog::test::literal_path_segments_are_never_empty_or_dot_segments
- `catalog/template.rs:269:46: replace || with && in UrlTemplate::parse` — killed by catalog::test::a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it (verified in the gap run below)
- `catalog/template.rs:303:9: replace UrlTemplate::query -> Option<&str> with None` — killed by catalog::test::a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it (verified in the gap run below)
- `catalog/template.rs:303:9: replace UrlTemplate::query -> Option<&str> with Some("")` — killed by catalog::test::a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it (verified in the gap run below)
- `catalog/template.rs:303:9: replace UrlTemplate::query -> Option<&str> with Some("xyzzy")` — killed by catalog::test::a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it (verified in the gap run below)
- `catalog/template.rs:321:13: replace || with && in UrlTemplate::fill` — equivalent (defence in depth): the host is joined from pattern-checked labels, so the parsed URL always has that host, no port, no userinfo
- `catalog/template.rs:322:13: replace || with && in UrlTemplate::fill` — equivalent (defence in depth): the host is joined from pattern-checked labels, so the parsed URL always has that host, no port, no userinfo
- `catalog/template.rs:334:28: replace || with && in check_caller_path` — killed by catalog::test::caller_paths_start_with_a_slash_and_hold_no_backslash_fragment_or_dot_segment (verified in the gap run below)
- `catalog/template.rs:334:48: replace || with && in check_caller_path` — killed by catalog::test::caller_paths_start_with_a_slash_and_hold_no_backslash_fragment_or_dot_segment (verified in the gap run below)

## mcp

Run: `cargo mutants -p connector_core --in-place -f core/src/mcp.rs -f 'core/src/mcp/*.rs' -f core/src/conventions.rs` (cargo-mutants 27.1.0), on connector-mcp at b089713d26 in its own worktree, stopped by order before the end: 162 of 232 mutants tested, 114 caught, 11 missed, 37 unviable, 0 timeout. Not reached: the rest of `mcp/discovery.rs`, and all of `mcp/oauth.rs`, `mcp/parts.rs`, `mcp/server_url.rs` (also not re-run after b04a1d6596). `conventions.rs`: 10/10 caught (also 0 survivors in connector-pipelines' run). Every survivor below now has a killing test, verified by the gap run (next section); line numbers are from b089713d26.

- `mcp.rs:187` match guard `!template.contains('{')` → `true` (hook `mcp_dcr`): killed by mcp::test::mcp_dcr_does_not_make_a_templated_base_url_a_fixed_server.
- `mcp/challenge.rs:72` match guard `in_header` → `true`: killed by mcp::challenge::test::a_parameter_opening_a_second_header_belongs_to_no_challenge.
- `mcp/connect.rs:270` match guard `p.iss_supported` → `true` (missing `iss`): killed by mcp::connect::test::a_callback_without_iss_connects_when_the_server_does_not_promise_it.
- `mcp/connect.rs:348` `&&` → `||` in `is_dns_label` (`!s.is_empty() && s.len() <= 63`): killed by mcp::connect::test::a_subdomain_is_one_dns_label_of_at_most_63_characters.
- `mcp/discovery.rs:87` `&&` → `||` in `Discovered::default_scopes`: killed by mcp::discovery::test::offline_access_is_asked_only_when_offered_and_only_once.
- `mcp/discovery.rs:265` `>` → `>=` in `Discovery::hit` (`until > now`): killed by mcp::discovery::test::a_cached_document_expires_at_its_expiry.
- `mcp/discovery.rs:274` `>=` → `<` in `Discovery::put` (prune when full): killed by mcp::discovery::test::a_full_cache_drops_only_what_has_expired_and_never_grows_past_its_cap.
- `mcp/discovery.rs:275` `>` → `==` / `<` / `>=` in the prune's `retain(until > now)` (3 mutants): killed by mcp::discovery::test::a_full_cache_drops_only_what_has_expired_and_never_grows_past_its_cap.
- `mcp/discovery.rs:277` `<` → `<=` in `Discovery::put` (insert below the cap): killed by mcp::discovery::test::a_full_cache_drops_only_what_has_expired_and_never_grows_past_its_cap.

## gap run

`cargo mutants -p connector_core --test-package connector_core --in-place -f crates/connector/connector/core/src/catalog/template.rs -f crates/connector/connector/core/src/catalog/identify.rs -f crates/connector/connector/core/src/mcp.rs -f 'crates/connector/connector/core/src/mcp/*.rs' -e '**/test.rs' -e '**/fakes.rs'` (cargo-mutants 27.1.0), `--in-place` only in a private `git archive` copy of ca5c038c44 (catalog and mcp sources unchanged since). Baseline: 354 mutants, 248 caught, 42 missed, 64 unviable, 0 timeout. Kill tests in 9a6e2e6a09; then `--iterate` on the 42: 39 caught, 3 missed (reasons below). Line numbers are from ca5c038c44.

Killed (each re-tested and caught):

- `catalog/identify.rs:47:18` guard `!(200..300).contains(&s)` → `false`: catalog::test::identify_treats_an_answer_outside_2xx_as_unavailable
- `catalog/template.rs:39:45`, `44:21`, `45:21`, `46:21`, `50:56` `&&` → `||` in `ValueKind::check`: catalog::test::each_value_kind_refuses_what_its_pattern_leaves_out
- `catalog/template.rs:78:9` `ValueKind::describe` → `""` / `"xyzzy"`: catalog::test::a_refused_value_names_the_shape_it_must_have
- `catalog/template.rs:108:5` `is_name` → `true`, `109:9` and `110:9` `&&` → `||`: catalog::test::names_start_with_a_lowercase_letter
- `catalog/template.rs:130:24` `||` → `&&` in `piece`: catalog::test::a_brace_in_a_label_or_segment_is_a_placeholder_that_does_not_fill_it
- `catalog/template.rs:269:46` `||` → `&&` in `UrlTemplate::parse`, `303:9` `UrlTemplate::query` → `None` / `Some("")` / `Some("xyzzy")`: catalog::test::a_url_template_keeps_its_literal_query_and_refuses_any_brace_in_it
- `catalog/template.rs:334:28`, `334:48` `||` → `&&` in `check_caller_path`: catalog::test::caller_paths_start_with_a_slash_and_hold_no_backslash_fragment_or_dot_segment
- `mcp.rs:187:42` guard `!template.contains('{')` → `true`: mcp::test::mcp_dcr_does_not_make_a_templated_base_url_a_fixed_server
- `mcp/challenge.rs:72:45` guard `in_header` → `true`: mcp::challenge::test::a_parameter_opening_a_second_header_belongs_to_no_challenge
- `mcp/connect.rs:270:21` guard `p.iss_supported` → `true`: mcp::connect::test::a_callback_without_iss_connects_when_the_server_does_not_promise_it
- `mcp/connect.rs:348:32` `&&` → `||` in `is_dns_label`: mcp::connect::test::a_subdomain_is_one_dns_label_of_at_most_63_characters
- `mcp/discovery.rs:87:58` `&&` → `||` in `default_scopes`: mcp::discovery::test::offline_access_is_asked_only_when_offered_and_only_once
- `mcp/discovery.rs:270:33` `>` → `>=` in `hit`: mcp::discovery::test::a_cached_document_expires_at_its_expiry
- `mcp/discovery.rs:279:24` `>=` → `<`, `280:41` `>` → `==` / `<` / `>=`, `282:24` `<` → `<=` in `put`: mcp::discovery::test::a_full_cache_drops_only_what_has_expired_and_never_grows_past_its_cap (fills the real 10,000-entry cap; runs in milliseconds)
- `mcp/discovery.rs:471:9` delete arm `429 | 500..=599` in `get_json`: mcp::connect::test::a_metadata_document_that_is_down_is_unavailable_not_missing
- `mcp/oauth.rs:61:9` `TokenResponse::scopes` → `None`: mcp::oauth::test::the_granted_scopes_are_read_when_the_server_names_them
- `mcp/oauth.rs:139:22` `||` → `&&` in `token_request`: mcp::oauth::test::a_busy_or_failing_token_endpoint_is_unavailable_not_a_refusal
- `mcp/parts.rs:110:45` `||` → `&&` in `McpEndpoints::resolve`: mcp::parts::test::a_request_naming_only_another_authority_is_refused_not_sent_to_the_server
- `mcp/parts.rs:154:28` guard `error == insufficient_scope` → `true`: mcp::parts::test::insufficient_scope_403_becomes_missing_scope (a 403 `invalid_token` challenge case)
- `mcp/server_url.rs:26:20` `>` → `==` / `>=` (URL length cap): mcp::server_url::test::a_pasted_url_may_be_up_to_2048_bytes
- `mcp/server_url.rs:43:9` delete arm `Some(Host::Domain(_))`: mcp::server_url::test::the_refusal_says_whether_the_host_is_private_or_an_address
- `mcp/server_url.rs:68:26`, `68:51` `&&` → `||` in `text`: mcp::server_url::test::only_the_slash_of_an_empty_path_is_dropped_from_the_text

Not killed, with reasons:

- `catalog/template.rs:321:13`, `322:13` `||` → `&&` in `UrlTemplate::fill`: equivalent (defence in depth). The host is joined from pattern-checked labels, so the parsed URL always has exactly that host, no port and no userinfo; no input can make one of the three checks fail alone.
- `mcp/parts.rs:245:34` `==` → `!=` in `McpRefresher::refresh`: log field only. It picks the `error_kind` label of the `connector.mcp.refresh_refused` warning; the result is `Unavailable` either way, and the core's tests capture no logs.

No mutant showed a bug in the code.
