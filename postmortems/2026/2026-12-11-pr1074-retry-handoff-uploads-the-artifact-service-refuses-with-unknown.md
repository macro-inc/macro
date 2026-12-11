---
pr: 1074
title: "fix(ci): retry handoff uploads the artifact service refuses with an empty Unknown status"
date: 2026-12-11
area: "ci"
crates:
  - "github-scripts"
paths:
  - ".github/scripts/upload-handoff-artifact.ts"
  - ".github/scripts/upload-handoff-artifact.test.ts"
  - "postmortems/2026/2026-12-11-pr1074-retry-handoff-uploads-the-artifact-service-refuses-with-unknown.md"
severity: internal
source: written
---

# fix(ci): retry handoff uploads the artifact service refuses with an empty Unknown status

[#1074](https://github.com/macro-inc/macro-internal/pull/1074).

## Symptom

After the dev deploy where the Docker builder dropped the email-service and event-stream-service image builds, the next three dev deploys of main failed before deploying anything. In each, a few `Build ... binaries` or `Build ... Lambda artifacts` jobs (email-service and event-stream-service among them in one run) failed on their first handoff upload with `Failed: rpc error: code = Unknown desc = unspecified message`, and `Deployment Summary` failed the run.

## Root cause

Namespace's artifact service refused some uploads at once (within 50 ms) with an empty `Unknown` status, for about half an hour. `upload-handoff-artifact.ts` retries only the one diagnostic seen before, a finalization `DeadlineExceeded`, and fails every other one on its first attempt. One refused upload out of about 30 build jobs failed the whole deploy.

## Fix

The classifier (now `retryableUploadFailure`) also accepts that exact `Unknown`/`unspecified message` diagnostic, and ignores the `=` rules the CLI frames its error with. The retry re-uploads the same verified bytes to the same attempt-scoped destination, up to three attempts with backoff, as for the finalize timeout. Any other diagnostic still fails at once.

## How it was found

Reading the failed build jobs of the dev deploys that followed the original failure.

## Prevention

`upload-handoff-artifact.test.ts` checks that the observed output, banner and footer included, is retried, and that an `Unknown` status with any other description is not.

## Prior art

- #10035 added the bounded retry for the finalize `DeadlineExceeded`; this extends its allowlist by one observed diagnostic.
- #1058, the same afternoon: the Docker builder dropped image builds mid-flight; its deploy step now retries those once.
