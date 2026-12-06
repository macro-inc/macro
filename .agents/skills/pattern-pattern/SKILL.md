---
name: pattern-pattern
description: How shared patterns are kept here — what a `pattern-*` skill is, when a shape stays a convention, gets a canonical crate, or is extracted and then linted, how role models work, the skill template, when to add or retire a pattern, and the index of every pattern skill. Load before adding, renaming, splitting or retiring a pattern skill, choosing or changing a role model, or when a change starts a shape the codebase will repeat.
---

# Pattern pattern

A pattern is a shape the codebase repeats on purpose: an HTTP endpoint, a queue
worker, a Postgres repository, an AI tool. Each one has a `pattern-<topic>`
skill in `.agents/skills/` that says how it is done here and names one role
model to copy. Rules say what must hold; a pattern skill is the map to the code
that already holds it.

## Role model

`pattern-queues`: it names one crate on `main` to copy (`crates/calendar/calendar_events`),
says why it is the model, and names what not to copy; the crate's `AGENTS.md`
carries the role-model line.

## How we do it

- **Three levels.** Move a pattern up a level only when the one below fails:
  1. **Convention.** The skill and its role model are enough. Most patterns.
  2. **Canonical crate.** Look for logic nested in or copied across crates
     (crypto, retries, egress guards, claim loops) and pull it into one
     canonical crate (`service_urls`, `kafka_util`); the skill says
     "use it".
  3. **Extract, then lint.** The lint lands right after the crate, in
     `rules/ast-grep/` or as a clippy ban, with an allowlist of the remaining
     hand-rolled copies, each tagged `# remove in <PR>`. Each migration PR
     deletes its line, so the allowlist is the remaining work and new copies
     fail at once.
- **Role model.** Exactly one crate or file that is the best current example,
  named by crate (crate paths move; see PR #10111). If it has an `AGENTS.md`
  with room under its size budget, that gets one line: "Role model for
  `pattern-<name>`; keep it exemplary, change the skill when you change the
  shape." (or just "Role model for `pattern-<name>`." when space is tight).
  Don't add an `AGENTS.md` or overrun its budget for that line; the skill
  naming the crate is enough. If no existing crate is good enough, build or
  fix one first. A skill that only lists counter-examples isn't done.
- **Template.** Frontmatter `name` (the directory name) and `description`
  ("How X is done here … Load before …"). About 60–100 lines:
  1. a one-paragraph summary;
  2. `## Role model`: the one crate or file, why, and what not to copy; a
     planned but unbuilt crate gets one line ("Target: `x` crate, PR #n");
  3. `## How we do it`: bullets;
  4. `## Rules`: links to `.agents/rules/` CS ids, ast-grep rules and checks,
     never restated;
  5. `## Gotchas`;
  6. `## Test`.
- **Scope.** Describe what is on `main`, or in the role model's PR when the
  skill depends on one. Link `docs/guides/` walkthroughs and crate
  `AGENTS.md` files instead of copying them. No forward-dated promises.
- **Where guidance goes.** A rule for certain paths goes in `.agents/rules/`; a
  step-by-step change goes in `docs/guides/`; a repeatable task that isn't a
  code shape is a workflow skill (`git`, `review`), not a pattern.
  See "Keeping guidance current" in the root `CLAUDE.md`.

## When to add, change or retire one

- **Add** a pattern when a change starts a shape that a second change will
  copy, or when review keeps correcting the same shape. Pick the role model in
  the same change and add the skill to the index below. The index is the only
  list: don't add `CLAUDE.md` rows; the description makes the skill findable.
- **Change** the skill in the same PR that changes its role model's shape.
  Moving the role model to a better crate updates the old and new crates'
  `AGENTS.md` lines, where they have one.
- **Retire** a pattern when the shape is gone or a canonical crate makes it
  one call: delete the skill, repoint every link (`git grep -w <name>`), and
  drop its index row and its role model's `AGENTS.md` line, if it has one.
- **Rename** with `git mv` and repoint every link and mention the same way.

## Index

| Skill | Covers |
| --- | --- |
| [pattern-ai-tool](../pattern-ai-tool/SKILL.md) | AI tools in a domain's inbound toolset |
| [pattern-attachment](../pattern-attachment/SKILL.md) | Entities as AI attachments |
| [pattern-background-jobs](../pattern-background-jobs/SKILL.md) | Workers, schedules, leases, outboxes |
| [pattern-cloudflare-worker](../pattern-cloudflare-worker/SKILL.md) | Cloudflare Workers |
| [pattern-collab-surface](../pattern-collab-surface/SKILL.md) | Collaborative markdown inside a feature |
| [pattern-config](../pattern-config/SKILL.md) | Config values, secrets, service URLs, queue names |
| [pattern-connected-accounts](../pattern-connected-accounts/SKILL.md) | User OAuth connections and token stores |
| [pattern-database](../pattern-database/SKILL.md) | Features on the reusable database engine |
| [pattern-encrypted-db](../pattern-encrypted-db/SKILL.md) | Secrets stored encrypted in Postgres with KMS |
| [pattern-entity](../pattern-entity/SKILL.md) | A new entity kind end to end |
| [pattern-external-provider](../pattern-external-provider/SKILL.md) | Calling a third-party API through a port |
| [pattern-feature-flags](../pattern-feature-flags/SKILL.md) | Feature flags, web and backend |
| [pattern-graphql](../pattern-graphql/SKILL.md) | GraphQL types, fields, loaders |
| [pattern-hex](../pattern-hex/SKILL.md) | Rust crate layout: domain, inbound, outbound |
| [pattern-http](../pattern-http/SKILL.md) | HTTP endpoints and clients |
| [pattern-importer](../pattern-importer/SKILL.md) | Importing data from another product |
| [pattern-lambda](../pattern-lambda/SKILL.md) | AWS Lambda handlers |
| [pattern-metered-gateway](../pattern-metered-gateway/SKILL.md) | Paid upstream calls: admit, meter, bill |
| [pattern-notifications](../pattern-notifications/SKILL.md) | Notifications to users |
| [pattern-observability](../pattern-observability/SKILL.md) | Traces and spans |
| [pattern-permissions](../pattern-permissions/SKILL.md) | Authentication, entity access, receipts |
| [pattern-pure-machine](../pattern-pure-machine/SKILL.md) | Stateful logic as a pure state machine with a thin async shell |
| [pattern-queues](../pattern-queues/SKILL.md) | SQS jobs and Kafka events |
| [pattern-realtime](../pattern-realtime/SKILL.md) | Live updates to open clients |
| [pattern-redis](../pattern-redis/SKILL.md) | Rate limits, caches, streams |
| [pattern-rpc](../pattern-rpc/SKILL.md) | Service-to-service calls |
| [pattern-sqlx](../pattern-sqlx/SKILL.md) | Postgres tables, queries, migrations |
| [pattern-testing](../pattern-testing/SKILL.md) | Writing and running tests |
| [pattern-typed-urls](../pattern-typed-urls/SKILL.md) | URLs as types |
| [pattern-web-data](../pattern-web-data/SKILL.md) | Web queries, mutations, the normalized cache |
| [pattern-webhooks](../pattern-webhooks/SKILL.md) | Inbound webhooks from providers |

## Rules

- [Keeping guidance current](../../../CLAUDE.md#keeping-guidance-current):
  one place per piece of guidance, never two versions of a rule.
- [AGENTS.md template](../../templates/AGENTS.md) for the role model's
  `AGENTS.md`.

## Gotchas

- A role model rots quietly. When you change one, reread its skill.
- Don't index a pattern that has no role model yet; write the skill when the
  model exists.
- A crate path in a skill goes stale when crates move into groups; name the
  crate (`crates/ai/teammates/brain_gateway`) and let readers find it.

## Test

Every path a skill names exists (`git ls-files` or `ls`), every relative link
resolves, every `name` matches its directory, and the `review` skill passes.
