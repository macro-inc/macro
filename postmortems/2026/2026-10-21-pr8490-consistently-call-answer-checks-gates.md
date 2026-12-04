---
pr: 8490
title: "fix(forms): consistently call answer checks gates"
date: 2026-10-21
area: "forms"
crates:
  - "docs"
  - "forms"
  - "models_forms"
  - "sdk"
  - "web"
paths:
  - "apps/docs/AGENTS.md"
  - "apps/docs/AI/mcp/tools/create-form.mdx"
  - "apps/docs/AI/mcp/tools/edit-form.mdx"
  - "apps/web/src/features/block-form/components/builder/booking-card.tsx"
  - "apps/web/src/features/block-form/components/builder/booking-link-dialog.tsx"
  - "apps/web/src/features/block-form/components/builder/section-card.tsx"
  - "apps/web/src/features/block-form/context/form-context.tsx"
  - "apps/web/src/features/block-form/core/form-layout.test.ts"
  - "apps/web/src/features/block-form/core/form-layout.ts"
  - "apps/web/src/features/block-form/core/form-model.ts"
  - "apps/web/src/features/block-form/core/layout-messages.test.ts"
  - "apps/web/src/features/block-form/core/layout-messages.ts"
  - "apps/web/src/features/block-form/primitives/create-builder.test.ts"
  - "apps/web/src/features/block-form/primitives/create-builder.ts"
  - "apps/web/src/features/block-form/primitives/create-respond.test.ts"
  - "apps/web/src/features/block-form/queries/form-layout-collaboration.test.ts"
  - "apps/web/src/features/block-form/queries/form-publication.test.ts"
  - "apps/web/src/features/block-form/queries/form-publication.ts"
  - "apps/web/src/features/block-form/views/builder-view.test.tsx"
  - "apps/web/src/features/block-form/views/builder-view.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/Forms.tsx"
  - "apps/web/src/lib/core/component/AI/component/tool/forms/ResultDetails.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/formSectionDetailOneOfFive.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/layoutProblemOneOf.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/forms/src/domain/authoring/contracts.rs"
  - "crates/forms/src/domain/authoring/models.rs"
  - "crates/forms/src/domain/authoring/validate.rs"
  - "crates/forms/src/domain/service/test/layout.rs"
  - "crates/forms/src/inbound/toolset/create_form.rs"
  - "crates/forms/src/inbound/toolset/edit_form.rs"
  - "crates/models_forms/src/detail.rs"
  - "crates/models_forms/src/error.rs"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/forms.md"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(forms): consistently call answer checks gates

[#8490](https://github.com/macro-inc/macro/pull/8490), merged 2026-10-21.

## Symptom

Form builders and tools used both “screener” and “gate” for the same conditional check.

## Root cause

_not recorded_

## Fix

Use “gate” across form builder labels, validation, booking copy, and AI tool descriptions. Record the terminology in `apps/docs/AGENTS.md` and update generated descriptions.

## How it was found

_not recorded_

## Prevention

Update the terminology expectations in `apps/web/src/features/block-form/core/form-layout.test.ts`.

## Prior art

None found.
