# <crate or directory name>

Status: legacy — do not extend; use `<replacement>` | migrating to `<target>`

## What it is

<1–2 sentences: product feature and role.>

## Scope

- Owns: <responsibilities>
- Not here: <neighbouring responsibility> → `<owner path>`

## Checks

- `<non-obvious test or codegen command>`

## Gotchas

- <non-obvious invariant an agent would get wrong; link a rule instead of restating it>

## Related

- Rules: `.agents/rules/<file>` · Skills: `<skill>` · Docs: `docs/<file>`

<!--
Writing rules:
- Create an AGENTS.md ONLY when this directory has non-obvious invariants,
  boundaries, check setup, or traps. Never create boilerplate files that only
  restate file listings, Cargo.toml deps, or `just rust-test -p <name>`.
- Hard CI ceiling: 50 lines and 3,000 bytes (target 20–45 lines), enforced by
  `checks/checks/python/agents_md_guardrails.py` (`just check` / CI). Wrap prose
  cleanly — never pack essays onto single lines.
- Never append PR changelogs, bug-fix narration, pixel/CSS specs, HTTP status
  tables, or Playwright test-case catalogs. Put deep runbooks or design notes in
  `docs/` or `README.md` and link them in one line; prefer enforcing invariants
  in code, types, `rules/ast-grep/`, `checks/`, or tests over prose.
- Delete empty sections instead of filling them. Omit Status for active dirs.
- Don't restate rules from `CLAUDE.md`, `CODING.md`, or `.agents/rules/`; link them.
- Every subdirectory AGENTS.md needs a sibling symlink: `ln -s AGENTS.md CLAUDE.md`.
-->
