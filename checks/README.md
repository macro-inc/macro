# Repository checks

Repository rules that a short script can check: file layout, naming, the shape
of the tree. Code structure belongs in [`rules/ast-grep/`](../rules/ast-grep/).

Run them all with `just checks` (or `python3 checks/run.py`); `just check` runs
them too, and every `PR CI` run does (`repository checks`, which
`CI gate` waits for). The Cargo layout check uses Git's tracked paths to check
directory names without scanning build output or untracked fixtures.

## Layout

- `run.py`: runs every check, then the tests.
- `proto_check.py`: validates non-vendored `.proto` files with `buf` (`build`,
  `format`, `lint`) against root `buf.yaml`. Invoked by `just check`,
  `just proto-check`, `just proto-fmt`, and PR CI (`code_check_proto.yml` via
  `nix develop .#proto-lint`). Vendored WhatsApp/Signal protos are excluded.
- `checks/python/<rule_name>.py`: one rule per file. Checks in another language
  get a sibling folder of `checks/python/`.
- `tests/`: unittest tests proving each check fails on the mistake it guards
  against.

## Add a rule

1. Add `checks/python/<rule_name>.py`, standard library only, runnable as
   `python3 checks/checks/python/<rule_name>.py` from the repository root.
2. Start it with a docstring: the rule and why it exists.
3. Print each finding as `path: message` and exit non-zero when there is one.
4. When a rule defines exceptions, record their reasons in the script and
   fail on stale entries. See [`crate_hex_split.py`](checks/python/crate_hex_split.py).
5. Add `tests/test_<rule_name>.py` that builds a temporary tree and shows the
   rule fails on the mistake, and passes without it
   ([`test_service_dir_names.py`](tests/test_service_dir_names.py)).

`run.py` finds the new files by itself; there is nothing to register.

## Email domain literals

The [email domain check](checks/python/macro_email_domain.py) rejects new
`@macro.com` literals in tracked source and configuration, including runtime
Markdown. It ignores case and reports each file's count and how far it exceeds
its baseline. Use feature flags for account-specific behavior. When removing
existing literals, lower the file's baseline count in the check or delete its
entry if none remain.

## Redundant tooltips

The [tooltip similarity check](checks/python/tooltip_similarity.py) rejects new
tooltips (`<Tooltip>`, `<Tooltip.Root>`, `tooltip=...`, and native HTML
`title=...`) whose text is more than 70% similar to the control's visible text,
evaluating both literals and localized `t('...')` strings across all repository
locales (`en` plus all translated catalogs under
`apps/web/src/lib/i18n/locales/`) with Unicode NFKC + casefold normalization.
Dynamic text counts too: each expression it cannot resolve matches only
itself, so a tooltip whose expression the trigger renders (`title={name()}`
around `{name()}`, or `TruncatedText`/`TruncatedCellText text={name()}`) or whose template reads
like the trigger's text fails, and a `Tooltip` with expression content whose own
trigger truncates must pass `measureTarget`. Text hidden where tooltips open
(`sr-only`, or `hidden` that only touch layouts undo) does not count as shown.
Icon-only controls, overflow-gated (`measureTarget`, `TruncatedText`) tooltips,
explicitly disabled tooltips, tooltips that add a keyboard shortcut, and
tooltips with an expression the trigger never renders are allowed. Its
baseline is empty: fix a new finding instead of adding it.
