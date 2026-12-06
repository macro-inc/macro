# connect/tooling

## What it is

Macro Connect's scripts, run from the repository root in `nix develop`
(recipes in `tooling/just/connect.just`, CI in `connect_tests.yml` and
`connect_nightly.yml`, which call these same scripts).

## Scope

- `test.sh` (`just connect-test`): every `connect_*` package (`packages.sh`)
  under nextest; `known-bugs.sh` runs each `connect bug:` test through it.
- `local.sh` (`just connect-local`): service, mock vendors, Postgres 17;
  `up`, `check`; `integration.sh` wraps its no-mock modes.
  `just connect-for-stack` runs `up` for a `CONNECT_LOCAL=true` Macro stack.
- `prepare-db.sh` (`just connect-prepare-db`): `connect_store`'s `.sqlx`.
- Bun tools (`*.ts`, `just connect-tooling-test`): deployment checks.
- `import-from-macro-connect.sh`, `import/`: imports from macro-connect; the
  `code` mode is retired (code changes are ported by hand), its `UPSTREAM`
  names the imported commit.
- `browser/`: Connect's own browser; its Python is a local recording helper.

## Gotchas

- Postgres comes from `lib/db.sh`: `CONNECT_DATABASE_URL`, or a compose
  project of its own per run. `DATABASE_URL` is never read: the dev shell
  pins it to MacroDB.
- Main Tests runs these crates on its Postgres 14; this tooling and prod
  use 17. A migration needing 15+ moves them out of Main Tests.
- Never from automation: `restore-rehearsal.sh` (AWS, prod stack),
  `calibrate.sh` (real vendors), `local.sh integration|acceptance`,
  `integration.sh` (all three refuse under CI), and the bun tools' `main`s.
- Scripts came from macro-connect at `import/code/UPSTREAM`. Bring an
  upstream change over with `git -C <macro-connect> diff <old> <new> --
  tooling docker-compose.yml ':!tooling/dispatch.sh'
  ':!tooling/builder-brief.md' | git apply -3 --directory=connect`.

## Checks

- `connect/tooling/known-bugs.test.sh`, `connect/tooling/local.test.sh`
- `just connect-tooling-test`, `just connect-local check`
