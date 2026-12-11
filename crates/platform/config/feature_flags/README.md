# Feature flags

Await one load for the authenticated Macro user ID, then read the stable snapshot
synchronously. Consumers depend on `FeatureFlags`; composition roots select an
outbound adapter. A variant counts as enabled. Missing flags read `false`/`None`;
a failed load returns `Err`, leaving fallback policy to the caller.

Tests enable the `test-utils` feature on `feature_flags_core` to use the in-memory loader.

```rust
use feature_flags_core::{FeatureFlags, FlagSnapshot, FlagValue, flags};
use feature_flags_core::fake::FakeFeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;

# async fn example() -> Result<(), rootcause::Report> {
let user_id = MacroUserIdStr::parse_from_str("macro|person@example.com")?;
let mut feature_flags = FakeFeatureFlags::default();
feature_flags.set(user_id.clone(), Ok(FlagSnapshot::new([
    (flags::ENABLE_ACTIVITY_FEED.key().into(), FlagValue::Boolean(true)),
])));
let snapshot = feature_flags.load(&user_id).await?;
assert!(snapshot.is_enabled(flags::ENABLE_ACTIVITY_FEED));
assert_eq!(snapshot.get(flags::ENABLE_TIME_TRACKING), None);
# Ok(())
# }
```

## Declared flags

Every flag is declared in the repository's `feature-flags.json`
(description, local default, optional hosted-dev fallback; flagPig seeds it).
Reads take a `Flag` (`FlagSnapshot::is_enabled`, `variant`, `get`,
`DefaultOffFlag::key`, `LocalFeatureFlags::new`), and the only `Flag`s are
the consts in `feature_flags_core::flags`, which `core/build.rs` generates
from that file, one per key: `enable-activity-feed` is
`flags::ENABLE_ACTIVITY_FEED`. Reading an undeclared flag is a compile error;
there is no run-time check. Cargo reruns the build script when the file
changes, and the script refuses a malformed file (unsorted or repeated keys,
a key that isn't kebab-case, an empty description, an unknown field).

A const holds only its key and `dev` value, so a binary contains the flags it
reads, never the file. In hosted dev (`Environment::Develop`) the readers
(`FeatureFlagsClient`, `LocalFeatureFlags`) mark each snapshot
`in_hosted_dev`, and `dev` is a fallback: a flag PostHog's answer doesn't
include at all (no such PostHog flag) reads its `dev` value; a flag PostHog
answers, on or off, reads PostHog's answer. So turning a flag off in PostHog
turns it off for hosted dev's services. (The web app's development builds
differ: there `dev` wins over PostHog; see the `feature-flags` skill.) Local
stacks and production never read `dev`.

Fakes and tests build snapshots keyed by `flag.key()`. `Flag::undeclared`
(feature `test-utils`) makes a flag the file doesn't declare, for this
crate's adapter tests; consumers use the declared consts.

Pass the authenticated user identifier used by frontend PostHog identification.
Do not substitute an email address, derive a new ID, or share one user's snapshot
with another. Snapshots have no automatic refresh; a new load creates a new one.
No flag is an authorization grant by itself.

## Global service evaluation

Use `ServiceFeatureFlags::load_service(ServiceContext::new("service-name"))` for
an explicit global rollout. Service contexts never fabricate Macro user IDs.
The strict transport and snapshot validation are shared with authenticated-user
loads. Consumers use one stable service context across human routes, background
jobs and lifecycle calls. Consumers may require a separate authenticated-user
load of the same key for actor cohorts; configure the service context explicitly
alongside those actors rather than using an owner identity for background work.
`FakeFeatureFlags::set_service` configures service results independently of users.

`polling::run` refreshes a composition-owned `DefaultOffFlag` every 60 seconds
(or the `FlagRefresh` interval), starting with an immediate read. It disables
the switch before the first load and on missing or failed evaluations;
cancellation interrupts an in-flight read. The consuming service owns the key,
stable context and synchronous setter.

## Configuration

No configuration is loaded from the environment by this crate. Each service
declares two fields in its own `MacroConfig`, loaded once at startup with the
rest of its config:

- `FEATURE_FLAGS_SOURCE` (`feature_flags_outbound::FlagsSource`, with
  `#[macro_config_default(FlagsSource::PostHog)]`): `posthog` (unset, every
  deployed config; origin `service_urls::PosthogUrl`) or `flagpig` (local
  stacks; origin `service_urls::FlagPigUrl`). flagPig is refused in every
  environment but `local`.
- `FEATURE_FLAGS_REFRESH_SECS` (`Option<NonZeroU64>`): how often polled and
  cached flags are re-read. Unset, as in every deployed environment, each
  reader keeps its own interval (`FlagRefresh::or(default)`); local stacks set
  2 seconds so a flag changed in flagPig shows without a restart.

The composition root turns them and its `environment` into one `FlagSettings`
(which reads the typed URLs itself), builds every reader from it, and passes `settings.refresh()`
to every poller, the local evaluation adapter and each consumer's TTL cache.

## One reader, chosen by config

Consumers stay generic over `FeatureFlags` / `ServiceFeatureFlags`. A
composition root builds its reader with one constructor and never decides a
flag by environment:

```rust,no_run
use feature_flags_outbound::{FeatureFlagsClient, FlagSettings, FlagsSource, Reader};
use macro_env::Environment;
use std::time::Duration;

# fn example() -> Result<(), rootcause::Report> {
// In a service: its config's `FEATURE_FLAGS_SOURCE`, `FEATURE_FLAGS_REFRESH_SECS`
// and environment. The origins come from `PosthogUrl` and `FlagPigUrl`.
let settings = FlagSettings::new(
    FlagsSource::FlagPig,
    None, // FEATURE_FLAGS_REFRESH_SECS unset
    Environment::Local,
)?;
let flags = FeatureFlagsClient::optional(
    &settings,
    None, // flagPig needs no PostHog key
    Duration::from_secs(3),
)?;
assert!(matches!(flags.map(|flags| flags.reader().clone()), Some(Reader::FlagPig(_))));
# Ok(())
# }
```

Each load is one `feature_flags.load` span (fields `source`, `flags`, and
`context` for a service load); don't wrap the client in a type that only adds
a span. With PostHog and no key, `optional` returns `None` and the caller's
flags are off; `new` requires the key (see below for which hosts use which). Email focus's local evaluation has the same
choice behind `LocalFeatureFlags::new`.

## A missing PostHog key

`FeatureFlagsClient::new` requires the project key: use it in every host whose
Doppler `dev` and `prd` configs have `POSTHOG_API_KEY` (authentication,
contacts, document storage, email, email focus, event stream, notification,
the agent harness). `FeatureFlagsClient::optional` (a blank or missing key:
no client, flags read off) is for hosts without one: the agent schedule
worker, the tools built into the MCP server (`agent_tools`), and the
`backfill_contacts` operator CLI. Each optional call site says why.

## flagPig adapter

`FlagPigFeatureFlags` reads the local stack's flagPig (`tooling/flagpig`):
each load is one `GET /api/flags` (`{"flags": {key: bool}}`), the same answer
for every user and service context. flagPig lists exactly the declared flags;
a key it doesn't list is missing (off).

## PostHog adapter

Construct once at the service composition root and clone to share its HTTP pool:

```rust
use feature_flags_outbound::posthog::PostHogFeatureFlags;
use macro_env::Environment;
use std::time::Duration;

# fn example() -> Result<(), rootcause::Report> {
let feature_flags = PostHogFeatureFlags::new(
    "https://us.i.posthog.com", // Use the project's regional ingestion origin.
    "injected-project-token".to_owned(),
    Duration::from_secs(3),
    Environment::Develop, // The service config's `environment`.
)?;
# Ok(())
# }
```

The constructor rejects blank keys, zero timeouts, and hosts with credentials,
paths, queries, or fragments. There is no silently disabled configuration. HTTP
is accepted for local tests/self-hosting; production should use HTTPS. The
adapter reads no configuration itself; `FeatureFlagsClient` passes it the
origin from `PosthogUrl`.

Each load makes one POST to `/flags/?v=2` with the project token and exact Macro
user ID. `evaluation_runtime: "server"` requests server/all-runtime flags;
`geoip_disable: true` prevents targeting by the backend's IP. Person targeting
uses PostHog's stored properties plus one override, `environment` (`prod`,
`dev`, or `local`), from the environment passed at construction; nothing
request-supplied can set it. Group targeting and other property overrides are
not supported.

Reads do not emit `$feature_flag_called` events, so this adapter alone does not
provide experiment exposure tracking.

Dev and prod share one PostHog project and the same Macro user IDs, so a flag
targeted only at user IDs turns on in both. Target dev-only rollouts with
`environment = dev`. The web client sends the same property: `prod`, `dev`,
or `local` for local stack bundles.

The response must contain a `flags` map and explicit boolean
`errorsWhileComputingFlags`. Computation errors, any nonempty `quotaLimited`
array, provider error fields, and per-flag `failed: true` reject the entire load.
Malformed JSON/types, mismatched flag keys, and non-success HTTP statuses also
fail. A healthy empty map succeeds. Disabled flags remain boolean `false` even
if the provider includes a variant. Error reports omit response bodies and
request URLs; the adapter logs neither credentials nor user details.

The configured timeout bounds the load, including response-body reading.
Redirects and retries are disabled. This adapter has no cache, polling, local
evaluation (see below), legacy-response fallback, or hidden per-key request. Callers choose whether to
propagate errors or use an explicit fallback, such as `FlagSnapshot::default()`.

Direct HTTP is intentional: the released `posthog-rs` 0.27.0 snapshot API keeps
computation-error/quota indicators private and may return partial evaluations as
`Ok`. It cannot preserve this crate's strict load-failure contract. This adapter
only maps remote results; PostHog still owns targeting and evaluation.

## Local evaluation adapter

`PostHogLocalFeatureFlags` evaluates named flags in memory, for a service that
checks a flag too often to pay for a remote load each time (the email focus
worker checks an owner per email event). It polls
`GET /flags/definitions?token=<project key>` with a project secret key
(`Authorization: Bearer`) at most every 5 minutes, sending the last `ETag` so an
unchanged poll is a `304`; a failed poll is retried after 30 seconds. A
`FlagRefresh` replaces both intervals. A `401`
or `402` (revoked key, quota) drops the definitions at once. Each poll is a
`feature_flags.definitions_poll` span, and a named flag absent from the
definitions is logged.

```rust
use feature_flags_outbound::posthog_local::PostHogLocalFeatureFlags;
use macro_env::Environment;
use std::time::Duration;

# fn example() -> Result<(), rootcause::Report> {
let feature_flags = PostHogLocalFeatureFlags::new(
    "https://us.i.posthog.com",
    "injected-project-token",
    "injected-secret-key".to_owned(),
    &[feature_flags_core::flags::ENABLE_EMAIL_FOCUS],
    Duration::from_secs(10), // Bounds each poll.
    feature_flags_core::FlagRefresh::default(), // Each poller's own interval.
    Environment::Develop,
)?;
# Ok(())
# }
```

A load evaluates only the named flags, with the person properties
`distinct_id` (the exact Macro user ID), `email` (the address in that ID, which
the web client also identifies with) and `environment`. It supports boolean
flags whose conditions compare those properties with `exact`, `is_not`,
`icontains`, `not_icontains`, `is_set` or `is_not_set`, plus a rollout
percentage, bucketed with PostHog's SHA-1 hash of `<flag key>.<distinct id>`
(checked against posthog-python's consistency vector).

It fails closed: a load fails when no poll has succeeded in the last hour, or
when a named flag uses anything else (variants, cohorts, groups, flag
dependencies, holdouts, early access, experience continuity, device bucketing,
another person property, another operator, boolean-like `exact` values, or any
set field it doesn't know, such as `early_exit`) and no
supported condition matched. A condition that matches decides even beside one
it can't evaluate, as in PostHog's SDKs. Inactive flags read `false`; deleted or
unknown flags are missing.

Wire references:

- [Official flags API](https://posthog.com/docs/api/flags)
- [Request runtime and GeoIP fields](https://github.com/PostHog/posthog/blob/master/rust/feature-flags/src/flags/flag_request.rs)
- [Official response types, including per-flag failures](https://github.com/PostHog/posthog/blob/master/rust/feature-flags/src/api/types.rs)
