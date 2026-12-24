---
pr: 15011
title: "fix(passwords): retry local vault init after empty output"
date: 2026-12-19
area: "passwords"
crates: []
paths:
  - "infra/local/openbao/start.sh"
  - "infra/local/openbao/test_persistence.py"
severity: internal
source: written
---

# fix(passwords): retry local vault init after empty output

[#15011](https://github.com/macro-inc/macro/pull/15011).

## Symptom

The local vault stayed sealed and uninitialized through repeated container
restarts. The startup loop timed out each time.

## Root cause

The shell creates `bootstrap.json.tmp` before the initialization command
writes credentials. A failure before the first byte left an empty file.
The startup guard treated its existence as evidence of recoverable output.

## Fix

Retry within the bounded readiness loop when the server reports uninitialized,
the final file is absent and the temporary file contains no data. Preserve
nonempty output for the existing recovery path.

## How it was found

Inspection of the persistent volume showed a zero-byte temporary file and
no final credentials. The same state reproduced the timeout on a fresh volume.

## Prevention

The disposable persistence test starts with empty temporary output and checks
initialization, automatic unseal, credential stability, version history and
one-time codes across restart and recreation.

## Prior art

- [#10398 review](https://github.com/macro-inc/macro/pull/10398#pullrequestreview-5879004561) identified the empty output left by a failed initialization.
- [#10043](https://github.com/macro-inc/macro/pull/10043) guarded existing credentials while Raft loads, when status can briefly report uninitialized.
