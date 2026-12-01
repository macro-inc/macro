# Packaged skills

Agent Skills (`skills/<name>/SKILL.md`) that ship inside `@macro-inc/teammate`,
so a runtime update delivers them. Claude Code loads this directory as a local
plugin (`plugins` in `behavior/agent/claude.ts`; no setting sources). Pi loads
`skills/` through its resource loader's `skillPaths`.

| Skill | Use it for | Never for |
|---|---|---|
| `humanizer` (vendored, MIT) | Prose a person will read: chat messages, emails, docs, status updates, once drafted | Code, scripts, data, JSON, commit messages, tool arguments, anything quoted back to a person |
