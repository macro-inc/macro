# harnessd

The agent sign-in daemon baked into the Macro computer image: owns each agent's
sign-in on the computer (today Claude, through `claude setup-token`) and
answers the JSONL protocol of `crates/ai/teammates/harnessd_protocol`. Tokens stay on the
computer. The image, unit and `claude` wrapper are `nix/macro-box`.

- `harnessd serve --socket ... --state-dir ... --claude ...` is a systemd
  service (user `macro`) serving the loop per socket connection over shared
  adapters, so a `sign_in_cancel` on one connection interrupts a
  `sign_in_complete` waiting on another.
- `harnessd` alone is the client the control plane execs through `Fleet::exec`.
  With no daemon it answers each request `error/unavailable` and exits 1. By
  hand: `echo '{"command":"status","agent":"claude"}' | harnessd`.

## Checks

- `just rust-test -p harnessd`
- After a Claude Code upgrade (pin in `nix/macro-box/_claude-code.nix`):
  `just rust-test -p harnessd -- --ignored` runs the real CLI
  (`HARNESSD_REAL_CLAUDE`, needs network): a URL, then `x#y` is `invalid_code`.

## Gotchas

- harnessd ships in the guest image: a change reaches computers only with a new
  image.
- `credential_id` is `sha256:` + the first 32 hex digits of
  SHA-256(`"harnessd claude credential v1\0"` + token): a stable, non-secret
  stand-in for the account. Never log the token, the pasted code or the
  fingerprint input; Debug impls redact them.
- Any CLI answer to a code ends that sign-in. CLI refusals answer
  `invalid_code`, never `malformed_code` (only the shape check before typing);
  no answer is `timeout`, an exit `failed`, a cancel `cancelled`. A retried
  complete after success answers `signed_in` from the file.
- A start within 10 minutes of a waiting one returns its URL; an older one is
  killed and replaced.
- The CLI runs in a 500-column PTY. Read screens through the `vt100` emulator,
  never by stripping escapes: the CLI uses cursor moves (`ESC[1C`) for spaces.
- The credential is stored atomically at `<state>/claude/credential.json`
  (0600, directory 0700). The image's `claude` wrapper drops the Macro gateway
  env and sets `CLAUDE_CODE_OAUTH_TOKEN` only when the file has a token; an
  unreadable or empty file keeps the gateway env and warns on stderr. Never
  write Claude's own `~/.claude/.credentials.json`.
