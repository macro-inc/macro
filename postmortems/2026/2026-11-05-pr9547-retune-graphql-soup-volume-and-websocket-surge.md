---
pr: 9547
title: "fix(monitoring): retune graphql soup volume and websocket surge monitors"
date: 2026-11-05
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/graphql-soup.ts"
severity: internal
source: backfilled
---

# fix(monitoring): retune graphql soup volume and websocket surge monitors

[#9547](https://github.com/macro-inc/macro/pull/9547), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Two GraphQL soup monitors on cloud-storage-service were tuned on traffic from before the `enable-graphql-soup` flag reached 100% (2026-10-27). Normal post-rollout traffic now crosses them, so they page and flap with no incident behind them:

- **Request volume surge** (`graphql-soup-request-volume`, warning 45k / critical 50k per 15 min). Its message still says "normal ~16k, weekly peak 42k". Alert 620 fired at 45,498 during ordinary US daytime traffic, with zero 5xx and p95 around 320ms.
- **Websocket upgrade surge** (`graphql-soup-websocket-surge`, warning 150 / critical 300 per 15 min). Its message still cites a pre-rollout max of 168. Today it raised alerts 609, 614, 616, 618 and 619, and most auto-closed within minutes.

## Fix

The query shape and the 15-minute window stay the same. Thresholds move to about 1.5x (warning) and 2x (critical) the observed post-rollout peak. Recovery thresholds sit between the two, so a value hovering around a threshold stays in one state instead of flapping:

```
              warn    warn_rec   crit     crit_rec   7-day peak
volume        75,000  60,000     100,000  80,000     51,052
websocket     1,200   950        1,800    1,400      733
```

What still fires:

- **Volume.** A herd that adds about 3.3k requests per minute for 15 minutes at the daytime peak reaches critical. That is roughly double the daytime rate. Warning needs about 1.6k/min extra at peak, or about 3.4k/min at a median hour.
- **Websocket.** About 70-110 extra upgrades per minute, sustained for 15 minutes, reach critical (5-8x the normal per-minute median of 13). Warning needs about 30/min extra at peak, or about 65/min at a median hour. A client reconnect loop sustains well above that. A single deploy herd is a one-off of about 300 and does not.

I didn't lengthen the evaluation window. Deploy herds are a fixed one-off count, so a 30- or 60-minute window doesn't absorb them any better than headroom does, and it would slow detection. The flapping came from thresholds sitting inside normal traffic. Moving them above it, plus recovery hysteresis, stops it.

Datadog's monitor validation endpoint accepts both new definitions.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
