# transcription

The call transcription agent: a Python LiveKit agent, `macro-transcriber`, that
joins a call's room, transcribes each participant and posts segments to cloud
storage. LiveKit Cloud builds it from the `Dockerfile`. Dispatching it and
storing transcripts is `crates/comms/call`. Check: `python -m unittest` here, after
`pip install -r requirements.txt` (PR CI: `code_check_transcription.yml`).

## Deploys

- Dev deploys on each push to `main` that changes this directory, prod on each
  published release (after cloud storage), both through `lk agent deploy` with
  a pinned CLI and the `cloud-storage-service` Doppler config's `LIVEKIT_*`
  credentials. Never deploy by hand without explicit permission.
- Every release rebuilds prod, and `requirements.txt` leaves most dependencies
  unpinned, so a release can ship newer ones than dev ran. Pin one that breaks.
- The agent's runtime env (`MACRO_API_URL`, `INTERNAL_CALL_SECRET`) lives in
  LiveKit Cloud secrets (`lk agent secrets`), not Doppler; deploys leave it.

## Gotchas

- `lk` reads `livekit.toml`, which deploys copy from the environment's file; it
  refuses credentials for any other project.
- The workflows are generated: change `deploy_transcription_agent.rs` in
  `xtask_workflows` (`LK_VERSION`, `LK_SHA256`), then `cargo x workflows`.
