---
pr: 14792
title: "fix(crm): show uncopied company deal fields as read-only"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
  - "apps/web/src/features/property/hooks/usePropertySelection.test.ts"
  - "apps/web/src/features/property/hooks/usePropertySelection.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/utils/builtInSuggestion.test.ts"
  - "apps/web/src/features/property/utils/company-deal-fields.ts"
  - "apps/web/src/features/property/utils/select-options.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/queries/properties/entity.ts"
severity: user-facing
source: written
---

# fix(crm): show uncopied company deal fields as read-only

## Symptom

Companies that still carried an uncopied legacy deal field (`Stage`, team
`Deal Stage`, `Owner`, or `Revenue`) rendered it in Record details › Properties
as an editable control or silently inert button while every edit or removal was
refused by `reject_company_deal_field`.

## Root cause

`mapGraphqlProperties` assigns placeholder `owner: { scope: 'system' }` to every
GraphQL-loaded entity property because `GraphqlProperty` omits `owner`.
`useEntityPropertiesQuery` already fetched the viewer's full definition list to
resolve select options, but `withDefinitionOptions` discarded `definition.owner`,
causing `isFrozenCompanyDealField` to return `false` for team-owned `Deal Stage`
properties on companies and render full edit and remove controls. Even when the
freeze check matched system deal fields, `EntityPropertiesSection` rendered them
inside the editable grid as button triggers without any note explaining that
deals now live on pipeline entries.

## Fix

Extend `withDefinitionOptions` and `useEntityPropertiesQuery` to restore
`definition.owner` alongside select options from the already-loaded definition
catalog, separate frozen company deal properties into a non-interactive read-only
block at the foot of `EntityPropertiesSection` with a short inline pluralized
note pointing to pipeline entries (visible on both desktop and touch), and filter
frozen deal definitions out of `usePropertySelection` when adding properties to
a company.

## How it was found

Code inspection of the GraphQL property read path (`mapGraphqlProperties`,
`useEntityPropertiesQuery`, `isFrozenCompanyDealField`) and `EntityPropertiesSection`
following investigation of visible legacy company Stage rows.

## Prevention

Unit regressions in `builtInSuggestion.test.ts` and `usePropertySelection.test.ts`
cover GraphQL owner restoration for team vs user `Deal Stage` and company
property-picker filtering. Updated `apps/web/src/features/property/README.md` and
`apps/web/src/features/crm/README.md` with the owner-restoration and read-only
presentation invariants.

## Prior art

- [#14100](https://github.com/macro-inc/macro/pull/14100): kept uncopied company deal values visible under the write freeze and introduced `isFrozenCompanyDealField` on the web side panel.
- [#14619](https://github.com/macro-inc/macro/pull/14619): cleaned up verified copied company deal values while intentionally preserving unresolved null-label and archived company rows.
- [#14783](https://github.com/macro-inc/macro/pull/14783): aligned the read-side copy proof with the copy's Stage precedence so copied custom-stage companies hide their legacy Stage automatically.
