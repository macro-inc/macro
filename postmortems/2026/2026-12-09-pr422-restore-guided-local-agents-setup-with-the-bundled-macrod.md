---
pr: 422
title: "fix(desktop): restore guided local-agents setup with the bundled macrod"
date: 2026-12-09
area: "desktop"
crates:
  - "web"
  - "docs"
  - "agent_tools"
paths:
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/web/docs/design-system-reference.md"
  - "apps/web/justfile"
  - "apps/web/native-commands.json"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/local-runtime/components/setup-checklist.tsx"
  - "apps/web/src/features/local-runtime/core/setup.test.ts"
  - "apps/web/src/features/local-runtime/core/setup.ts"
  - "apps/web/src/features/local-runtime/local-runtime-host.tsx"
  - "apps/web/src/features/local-runtime/local-runtime-setup.tsx"
  - "apps/web/src/features/local-runtime/primitives/local-runtime-setup.test.ts"
  - "apps/web/src/features/local-runtime/primitives/local-runtime-setup.ts"
  - "apps/web/src/features/local-runtime/queries/bundled-runtime.test.ts"
  - "apps/web/src/features/local-runtime/queries/bundled-runtime.ts"
  - "apps/web/src/features/local-runtime/queries/setup-capabilities.ts"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-dialog.tsx"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.test.tsx"
  - "apps/web/src/features/local-runtime/views/local-runtime-setup-panel.tsx"
  - "apps/web/src/features/settings/Harness.tsx"
  - "apps/web/src/features/settings/RuntimePairingPage.tsx"
  - "apps/web/src/features/settings/components/local-runtime-card.tsx"
  - "apps/web/src/features/settings/components/local-runtime-prompt.test.tsx"
  - "apps/web/src/features/settings/components/local-runtime-prompt.tsx"
  - "apps/web/src/features/settings/components/runtime-setup-steps.test.tsx"
  - "apps/web/src/features/settings/components/runtime-setup-steps.tsx"
  - "apps/web/src/features/settings/core/settings-search.ts"
  - "apps/web/src/features/ui-gallery/toast-inventory.tsx"
  - "apps/web/src/lib/i18n/locales/en/local-runtime.ts"
  - "apps/web/src/lib/queries/agents/agents.ts"
  - "apps/web/src/lib/queries/harnesses/harnesses.ts"
  - "apps/web/src/lib/tauri/MacrodPairingApprover.test.tsx"
  - "apps/web/src/lib/tauri/MacrodPairingApprover.tsx"
  - "apps/web/src/lib/tauri/macrod.ts"
  - "apps/web/tests/ui/local-runtime/fixture.tsx"
  - "apps/web/tests/ui/local-runtime/index.html"
  - "apps/web/tests/ui/local-runtime/playwright.config.ts"
  - "apps/web/tests/ui/local-runtime/setup.browser.e2e.ts"
  - "apps/web/tests/ui/local-runtime/vite.config.ts"
  - "crates/ai/primitives/agent_tools/src/self_knowledge.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/settings.md"
  - "nix/tauri-desktop.nix"
  - "postmortems/2026/2026-12-09-pr422-restore-guided-local-agents-setup-with-the-bundled-macrod.md"
  - "rules/ast-grep/ts-feature-components-presentational.yml"
  - "rules/ast-grep/ts-feature-core-pure.yml"
  - "rules/ast-grep/ts-feature-data-no-ui.yml"
  - "rules/ast-grep/ts-feature-layers-use-context.yml"
  - "rules/ast-grep/tsx-feature-components-presentational.yml"
  - "rules/ast-grep/tsx-feature-core-pure.yml"
  - "rules/ast-grep/tsx-feature-data-no-ui.yml"
  - "rules/ast-grep/tsx-feature-layers-use-context.yml"
severity: user-facing
source: written
---

# fix(desktop): restore guided local-agents setup with the bundled macrod

[#422](https://github.com/macro-inc/macro-internal/pull/422).

## Symptom

On the desktop app, Settings › Machines › New machine (and the agent form's
On your machine) told the user to install macrod with `curl | sh` and pair it
with a code, though the app already bundles and supervises macrod.

## Root cause

macro-inc/macro#12961 removed the web half of the desktop local runtime setup
(the This computer card, first-run prompt, composer invitation and bridge
calls) after a product decision, while the Tauri `macrod_*` commands stayed
registered. `RuntimeSetupSteps` then had no desktop branch, so every desktop
user saw the standalone install steps.

## Fix

Restore the web side of the setup over the existing commands, and make
`RuntimeSetupSteps` open on this computer's guided setup when the desktop app
reports a bundled macrod (`machineSetupRoute`), with the install steps one
click away for another machine. `macrodSupport` reads a build without the
command as unsupported, so older desktop builds and the web keep the install
steps. The product owner reversed the earlier decision for this flow.

## How it was found

Code reading: the desktop commands were still registered in
`desktop/macrod.rs` with no web caller.

## Prevention

`runtime-setup-steps.test.tsx` pins the three cases (bundled macrod: guided
setup and no `Install macrod`; no bundled macrod; web), `bundled-runtime.test.ts`
pins the fail-soft probe, and the restored browser suite runs with
`just test-local-runtime-browser`.

## Prior art

- macro-inc/macro#12784: a computer paired to another account must stop setup at once instead of retrying; kept in the restored flow.
- macro-inc/macro#11116: Macro AI's self-knowledge must carry current macrod setup steps; its desktop line is restored here.
