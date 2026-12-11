# feature_flags_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`feature_flags`](../AGENTS.md).

## Map

- `source`: `FlagSettings` (`FEATURE_FLAGS_SOURCE`, `FEATURE_FLAGS_REFRESH_SECS`, environment, typed URLs) and `FeatureFlagsClient` / `LocalFeatureFlags`, the one selection, one `feature_flags.load` span per load; hosted dev's snapshots answer declared `dev` values.
- `flagpig`: The local stack's flagPig (`GET /api/flags`): exactly the declared flags.
- `posthog`: Strict remote evaluation through PostHog's V2 `/flags` endpoint.
- `posthog_local`: Local evaluation of chosen PostHog flags from their polled definitions.
