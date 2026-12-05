# Packaged skills

Agent Skills (`skills/<name>/SKILL.md`) that ship inside `@macro-inc/teammate`,
so a runtime update delivers them. Every Pi session, wakes and calls, loads
`skills/` through its resource loader's `additionalSkillPaths`
(`behavior/context/pi.ts`, from `behavior/agent/skills.ts`); nothing else is
discovered.

| Skill | Use it for | Never for |
|---|---|---|
| `humanizer` (vendored, MIT) | Prose a person will read: chat messages, emails, docs, status updates, once drafted | Code, scripts, data, JSON, commit messages, tool arguments, anything quoted back to a person |
| `home-manager` | Your computer's environment: installing tools, setting them up, trying, rolling back (`home/` in the brain, Home Manager) | The brain's own JavaScript packages |
