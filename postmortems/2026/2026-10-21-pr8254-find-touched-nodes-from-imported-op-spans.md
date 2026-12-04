---
pr: 8254
title: "fix(sync-service): find touched nodes from imported op spans"
date: 2026-10-21
area: "sync-service"
crates:
  - "sync-service"
paths:
  - "services/sync-service/AGENTS.md"
  - "services/sync-service/README.md"
  - "services/sync-service/src/state.rs"
  - "services/sync-service/src/state/test.rs"
  - "services/sync-service/tests/multi_writer_history.test.ts"
severity: user-facing
source: backfilled
---

# fix(sync-service): find touched nodes from imported op spans

[#8254](https://github.com/macro-inc/macro/pull/8254), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Opening some markdown docs in prod (for example `01a14fba-…`) fails sync. The websocket closes with 1006, and the client logs `Failed to receive initial sync {type: timeout}`. It then renders its stale local or S3 copy, so sections look missing or empty, and nothing tells the user. Server-side AI edits to the same docs fail with `502 initial sync failed`.

The cause is in the Durable Object. Every imported update runs blame tracking, and blame found the touched Lexical nodes with `LoroDoc::diff(before, after)`. `diff` checks the document out at both versions. AI edits come from a pool of writers that switch peer ids on every keystroke. On histories that interleave many peers like that, `diff` costs about 32 ms per update in wasm, and the cost stays for every later edit.

The object handles one request or message at a time (`mutation_barrier`). AI typing at about 100 updates/s therefore queues connects past the front worker's 4.5 s `DEFAULT_TIMEOUT_MS`. The front worker answers 408, which the browser sees as close 1006. Acks time out too, so the AI worker's WAL resends and adds more load.

Measured on the real wasm worker in Miniflare (the new test): after 15,000 interleaved keystrokes from three writers, 300 more keystrokes took a median of **9.7 s** to be acknowledged. With this change they take **0.36 s** (5 alternating runs per side).

## Fix

```
before:  import ─► diff(frontiers_before, frontiers_after)   // checkout ×2, grows with history
after:   import ─► for span in vv_after − vv_before:
                       get_changed_containers_in(span)        // reads only the new ops
```

The touched containers come from the op spans the import added, not from a document diff. The node ids reported to blame are the same. The new unit test pins this for node creation, several peers in one update, and an update that waits on its dependencies. A native comparison across 6,600 multi-writer updates found 0 mismatches against the `diff` result.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `services/sync-service/tests/multi_writer_history.test.ts`

## Prior art

_not recorded_
