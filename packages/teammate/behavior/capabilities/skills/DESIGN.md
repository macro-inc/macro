# Skills

A skill is a capability with a contract: a whole job (sign in, sign up,
read the code from my mailbox) done the same tested way every time. The
spec is "Packaged skills for agent teammates" (bead mac-goz5.22).

| File          | What it is |
|---------------|------------|
| `skill.ts`    | `skill({...})`: the contract (name, version, "use when", zod input and output, needs, preconditions, guidance, run), checked when it loads, packed for the runner; `granted` cuts the kit to the needs. |
| `outcome.ts`  | The closed outcome: `ok`, `blocked`, `needs_owner`, `failed`. `stop(outcome)` ends a run from any step. |
| `kit.ts`      | The step kit `s` a skill composes: browser subgoals, vault pastes, mailbox codes and links, proof. A port. |
| `proof.ts`    | Whether a proof holds on a page: read from the page, never from a model. |
| `library.ts`  | Which skill a name means (own, then team, then macro), text search over "use when", the contract as text, catalog entries, a run. |
| `replay.ts`   | Replay tests: a recorded run in, the skill's decisions out. |
| `index.ts`    | The `skills` module: `findSkills`, `describeSkill`, `runSkill`. |
| `steps.ts`    | The real kit: browser steps, vault pastes (copy, then paste, in the agent's process), mail codes and links read with a wait. |
| `subgoal.ts`  | A subgoal on the model path (`subgoal.md`, `claudeSubgoal`): one `quick`-role choice per step, checked against the page. The browser's fast loop replaces it with the same request and result. |
| `telemetry.ts`| A run as one `skill.run` span (name, version, source, outcome, counts), a `skill.subgoal` or `skill.grant` child per step, and a line in the `skills` work log of the hosts and vault items it touched. |
| `switches.ts` | Turning skills off: the owner's `config/skills.json` (`{ "disabled": [...] }`, read on every use; missing means all on). An operator hold will be another layer. Off skills aren't found and run as `blocked`. |
| `routing.ts`  | Routing at wake time: a yes/no question per skill that is on, to Macro's decision model, within 1 s; at most two sure skills go at the end of the wake's system prompt (`showSkills`). Its `skill.route` span records the outcome, how many skills were asked about, the chosen ones by name, the surest answer and the top answers as `name=0.93` (`routeAttributes`), never the request. |
| `self.ts`     | Self skills: what they may read (skill tallies, the changes log), propose (a schedule's timing), and the gates the agent's process applies before making a change: base spacing (the heartbeat 15 min to 4 h, others at most every 15 min) and rate limits (1 per target a day, 3 a week, frozen 7 days after an owner revert). Every proposal is a line in `state/memory/self/changes.jsonl`. |
| `context.ts`  | The area's context: the package's skills and a run with the real kit. |

The package's skills live in `packages/teammate/skills/<name>/`, listed in
`skills/index.ts`. Guides (Agent Skills, `plugin/skills/<name>/SKILL.md`,
which the brain loads and applies itself, such as the vendored humanizer)
are listed in `skills/guides.ts` with their origin and license: findSkills
and describeSkill know them as `macro/<name>`, and runSkill refuses them.

- **A skill never holds a value or a selector.** Steps are high level; a
  vault value goes from the vault to the clipboard to the field, inside the
  agent's process.
- **Only `failed` counts against a version.** `blocked` is outside the
  skill (a site down, no vault access, a precondition); input that doesn't
  fit is the caller's mistake and throws.
- **The catalog gets one line for all skills**: the `skills` module's. Each
  skill is still in the catalog as kind `skill`, by full name, for
  `describe`.
- **Input and output are zod**, unlike a capability function's plain types:
  a skill's input arrives as data, and the runner is the boundary.
- **A changed skill gets a new version.** `skills/versions.json` records
  each package skill's version and a hash of its folder (tests aside);
  `skills/test/versions.test.ts` fails a change without a raise.
