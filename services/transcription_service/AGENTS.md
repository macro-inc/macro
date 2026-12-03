# transcription

## What it is

The call transcription agent (Calls): a Python LiveKit agent, `macro-transcriber`,
that joins a call's room, transcribes each participant and posts the segments to
cloud storage. It runs on LiveKit Cloud, which builds it from the `Dockerfile`.

## Start here

- `transcriber.py`: the agent; `test_transcriber.py`: its unit tests.
- `livekit.dev.toml`, `livekit.prod.toml`: the LiveKit Cloud project and agent
  id of each environment.

## Scope

- Owns: speech-to-text, speaker clustering, posting transcript segments.
- Not here: dispatching the agent into a room and storing transcripts →
  `crates/comms/call` (`POST /call/{room_name}/transcript`), served by
  `services/document_storage_service`.

## Deploys

- Dev: every push to `main` that changes this directory
  (`deploy_transcription_agent.yml`). Prod: every published release
  (`release-production.yml`), after cloud storage. Both run `lk agent deploy`
  with a pinned LiveKit CLI; the credentials are `LIVEKIT_SERVER_URL`,
  `LIVEKIT_API_KEY` and `LIVEKIT_API_SECRET` from the `cloud-storage-service`
  Doppler config, read through its Secrets Manager sync.
- Every release rebuilds prod, even with no change here, and `requirements.txt`
  leaves most dependencies unpinned: a release can ship newer dependencies
  than dev last ran. Pin a dependency that breaks.
- The agent's runtime env (`MACRO_API_URL`, `INTERNAL_CALL_SECRET`)
  lives in the agent's LiveKit Cloud secrets, not in Doppler; a deploy leaves
  it unchanged (`lk agent secrets` to view or change it).
- By hand: dispatch `Deploy Transcription Agent` with `dev` or `prod`, or
  `just deploy-dev` / `just deploy-prod` (needs `lk` and a LiveKit project
  login); `just status` and `just logs` read the deployed agent.

## Checks

- `python -m unittest` in this directory, after `pip install -r requirements.txt`
  (PR CI runs it on changes here: `code_check_transcription.yml`).

## Gotchas

- `lk` reads `livekit.toml`, which the deploys copy from the environment's
  file; it refuses credentials for a project other than the file's subdomain.
- The workflows are generated: change
  `tooling/xtask/crates/xtask_workflows/src/workflows/deploy_transcription_agent.rs`
  (the CLI version and digest are its `LK_VERSION` and `LK_SHA256`), then
  `cargo x workflows`.
