# gh_workflow

The typed GitHub Actions workflow model that `xtask_workflows` builds and
serializes into `.github/workflows`. Vendored from
[tailcallhq/gh-workflow](https://github.com/tailcallhq/gh-workflow) 0.8.1
(commit `ef51106c4c4152f595dc6d18295d78a5ca3c54f9`, Apache-2.0, see `NOTICE`).
We own it now: change it here instead of patching rendered YAML in
`xtask_workflows`. Workflow rules: `.agents/rules/infra/github-workflows.md`.

## Checks

- `just rust-test -p gh_workflow -p xtask_workflows`
- `just x workflows --check`; a change meant to keep output identical must also
  print `no semantic changes` from `just x workflows diff`.

## Gotchas

- Keep `LICENSE` and `NOTICE`; Apache-2.0 requires them for the derived code.
- Every serialized field must be a real GitHub key; anything else renders YAML
  GitHub rejects.
- Rendering parses every `${{ }}` (and bare `if:`) with `src/expr.rs`, fails on
  an unknown context or function or one its key doesn't offer
  (`expr/scope.rs`), and re-spells it canonically, so raw text and the typed
  builders render the same bytes. `src/references.rs` checks needs, outputs,
  step ids and cycles; composite actions (`src/action.rs`) get the same checks.
- `src/yaml.rs` is our emitter: a change rewrites every workflow file, so it must
  keep `strings_read_back_unchanged` passing and `just x workflows diff` empty.
