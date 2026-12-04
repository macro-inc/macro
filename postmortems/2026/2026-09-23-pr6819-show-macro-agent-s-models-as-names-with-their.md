---
pr: 6819
title: "fix(web): show Macro Agent's models as names with their provider logo"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/ModelSelector.test.tsx"
  - "apps/web/src/features/agents-view/components/ModelSelector.tsx"
  - "apps/web/src/features/agents-view/components/model-label.ts"
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
  - "apps/web/src/features/block-agent/component/compose-agent-session-options.ts"
  - "apps/web/src/features/block-agent/component/parts/ControlPart.test.tsx"
  - "apps/web/src/features/block-agent/component/parts/ControlPart.tsx"
  - "apps/web/src/features/block-agent/component/parts/SubagentToolCall.tsx"
  - "apps/web/src/features/block-agent/component/sidepanel/AgentSidePanelSections.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.test.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/lib/core/component/AI/component/ProviderIcon.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ModelCatalogPicker.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/modelCatalog.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.test.ts"
  - "apps/web/src/lib/core/component/AI/constant/model-label.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/create-magic-chip-model.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/presentation.ts"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(web): show Macro Agent's models as names with their provider logo

[#6819](https://github.com/macro-inc/macro/pull/6819), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Macro Agent's in-memory harness keeps no display names for its models, so it reports each model's slug as its name. Every surface that printed that name verbatim showed a raw id — `anthropic/claude-sonnet-5` in the composer pill, in the touch model sheet, in the session side panel, in the "Model set to …" line — where the rest of the app says "Sonnet 5". None of those places showed a provider logo either.

- `modelLabel` moves out of `agents-view` into the core AI constants beside `MODEL_PRETTYNAME`, and now reads an unknown slug as a name (`anthropic/claude-sonnet-3.8` → "Sonnet 3.8", `openai/gpt-5-mini` → "GPT-5 mini") instead of passing it through lowercase. A name the runtime actually has is still preferred; a "name" that is only the id again is ignored.
- `ProviderIcon` exports the picker's `ModelIcon` (provider logo, sparkle for an unknown provider), so the agent composer, the catalog picker, and the agent picker all badge models the same way.
- `AgentModelSelector` — the composer control on both the touch sheet and the desktop popover — routes its trigger and its rows through `modelLabel` and `ModelIcon`.
- The side panel's Model row, the control line, a subagent's reported model, and the magic chip header read the same label.
- Model search also matches ids, so a model labelled "Sonnet 5" is still findable by typing `claude`.

## How it was found

_not recorded_

## Prevention

- `bun run test` in `apps/web`: new `model-label.test.ts` and `AgentModelSelector.test.tsx` (desktop popover and touch sheet, label text plus `data-ai-provider`), plus the existing suites. The pre-existing failures in `scripts/agent-fold.test.ts`, `scripts/cache-wasm/*`, and `src/websocket/*` are environmental (`spawn just ENOENT`, S3, local socket) and unrelated.
- `just check` and `bun run check` (tsc + biome) pass.
- Exercised in a browser against the local stack. The gallery at `/app/component/agent-ui` grows a slug-named catalog beside the Cursor-shaped one, which gives the before/after below; a real Macro Agent session on the same stack confirms it end to end against the harness's own catalog.

Touch sheet, before and after:

[Touch model sheet before and after](https://cursor.com/agents/bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmobile_agent_model_sheet_before_after_v2.png)

Desktop composer pill, before and after:

[Desktop composer pill before and after](https://cursor.com/agents/bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdesktop_agent_model_pill_before_after.png)

A live Macro Agent session on the local stack — the harness's real catalog in the menu, and the session side panel's Model row:

[Live agent composer model menu with provider logos](https://cursor.com/agents/bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flive_app_agent_model_menu.png)

[Session details panel showing Model: Sonnet 5 with the Claude logo](https://cursor.com/agents/bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Flive_app_session_details_model_row.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-e0ea4c34-fce6-4cac-9f31-dbde56ea0310&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
