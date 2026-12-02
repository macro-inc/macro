# genui-eval

## What it is

Part of generative UI in agent chat: an eval harness that runs Macro's real
model-facing interface for views (ExecuteCode's `execution.views.present` in
agent sessions, `DisplayResults` in legacy chat) against real models, and
records what they present, so the prompt, schema and widgets can be iterated
over rounds. Not shipped; run by hand.

## How it works

`interface/` (Rust, workspace member `genui_eval_interface`) prints the session
and chat system prompts and tool definitions as production builds them at this
commit, for a person without or with the `enable-generative-ui` flag
(`dynamic_ui::Offer`), from the functions the hosts call for that offer
(`execute_code_description`, `prompt::code_mode::with_generative_ui`,
`tools_for_chat`), and decodes views with `dynamic_ui::decode_offered_view`. Each case's history
is: the ask, an earlier ExecuteCode (or chat tool) call that read the data, and
its result. The model's next programs run in bun (`src/sandbox/runner.ts`) with
a stubbed `macro` that answers only the case's reads and a `present` that
throws production's decode error text. Up to three program (or
`DisplayResults`) rounds, discovery calls aside, then Claude
Opus judges each final view.

## Start here

- `scenarios.ts`: the cases, their synthetic data and the facts a view must keep.
- `src/run.ts`: the history, the tool answers and the metrics.
- `src/providers/`: Anthropic, OpenAI and Gemini calls, shaped like `crates/agent`'s.

## Recipes

- Run a round (inside `nix develop`, from the repository root; keys come from
  Doppler `local/lcl_personal`): `bun tooling/genui-eval/src/main.ts --round <n>`.
  `--offer views` runs today's widgets (round 0's baseline; the default is
  `generative-ui`). Narrow with `--models`, `--cases`, `--surfaces session,chat`; `--report-only`
  rebuilds `summary.md` and `views.json` and judges unjudged records.
- Screenshot a round (desktop light, phone dark) through the web's transcript
  fixture (`apps/web/src/features/dynamic-ui/browser-test`): add `--screenshots
  [--shots-dir <dir>]`, with `--report-only` to skip the model runs;
  `--shots-views <id,...> --shots-all-themes` renders chosen views in all four
  device and theme combinations. It uses
  `PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH` or Nix's chromium.
- Add a case: a `scenarios.ts` entry whose `fetch` body makes exactly its
  `reads`; `bun test tooling/genui-eval/src` checks the stub answers them.

## Checks

- `bun test tooling/genui-eval/src`
- `bun x tsc -p tooling/genui-eval/tsconfig.json`
- `cargo build -p genui_eval_interface`

## Gotchas

- Programs are not type-checked against the SDK as production does, so a
  wrong `present` argument fails at decode, not at type check.
- The session prompt is the routed one without per-turn SDK docs or user
  memory; tools are the eager ones (`LoadTools` and the like answer "not
  available"). Chat's read tools all return the case's data.
- The fixture fakes workspace previews; each entry's `items` names the ids in
  its case's data. Calendar agendas and query lists have no fake and show
  their empty state.
- `results/<round>/` holds full transcripts; commit `summary.md` and
  `views.json` (the web screenshot fixture), not the per-run JSON.
