# git_patch

Parses git-style unified diffs into per-file facts, cuts them to a byte
budget, and defines the changeset-summary wire types that both agent session
changes (`crates/ai/sessions/agent_changes`) and GitHub pull requests
(`crates/integrations/github_pull_requests`) are read through, so clients see the same
status and line counts whichever produced the patch.

## Gotchas

- `budget_patch` truncates per file (`MAX_FILE_PATCH_BYTES`) and overall
  (`MAX_PATCH_BYTES`); a parser change that reorders when budgeting runs can
  silently change what a client sees as truncated versus complete, in both
  features at once.
