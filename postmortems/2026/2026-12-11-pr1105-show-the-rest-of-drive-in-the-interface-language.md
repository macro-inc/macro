---
pr: 1105
title: "fix(drive): show the rest of Drive in the interface language"
date: 2026-12-11
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/FileDownloadHeader.tsx"
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/entity-detail/FileSplitHeader.tsx"
  - "apps/web/src/components/ui/components/MultiSelectItemContent.tsx"
  - "apps/web/src/components/view-shell/MobileFilterDrawer.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/use-view-control-hotkeys.ts"
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/connector-import/components/provider-row.tsx"
  - "apps/web/src/features/connector-import/components/security-note.tsx"
  - "apps/web/src/features/connector-import/connector-import.tsx"
  - "apps/web/src/features/connector-import/core/catalog.ts"
  - "apps/web/src/features/connector-import/core/providers.ts"
  - "apps/web/src/features/connector-import/views/import-dialog.tsx"
  - "apps/web/src/features/drive-view/components/DriveBreadcrumbs.tsx"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/drive-view/components/drive-file-dropzone.tsx"
  - "apps/web/src/features/drive-view/components/drive-navigation.tsx"
  - "apps/web/src/features/drive-view/components/file-detail-operations.tsx"
  - "apps/web/src/features/drive-view/components/file-detail-skeleton.tsx"
  - "apps/web/src/features/drive-view/components/folder-composer.tsx"
  - "apps/web/src/features/drive-view/core/breadcrumbs.ts"
  - "apps/web/src/features/drive-view/core/drive-share-provenance.ts"
  - "apps/web/src/features/drive-view/core/location-label.test.ts"
  - "apps/web/src/features/drive-view/core/location-label.ts"
  - "apps/web/src/features/drive-view/core/types.ts"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/drive-view/drive-redesign-host.ts"
  - "apps/web/src/features/drive-view/drive-view-skeleton.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.tsx"
  - "apps/web/src/features/drive-view/folder-compose-view.tsx"
  - "apps/web/src/features/drive-view/views/CanvasDetail.tsx"
  - "apps/web/src/features/drive-view/views/CodeDetail.tsx"
  - "apps/web/src/features/drive-view/views/DriveCallDetail.tsx"
  - "apps/web/src/features/drive-view/views/ImageDetail.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/features/drive-view/views/UnknownDetail.tsx"
  - "apps/web/src/features/drive-view/views/VideoDetail.tsx"
  - "apps/web/src/features/drive-view/views/create-folder.tsx"
  - "apps/web/src/features/drive-view/views/drive-filter-drawer.tsx"
  - "apps/web/src/features/drive-view/views/drive-filter-menu.tsx"
  - "apps/web/src/features/drive-view/views/drive-folder-hierarchy.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/src/features/drive-view/views/drive-list.tsx"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/mobile/drive-redesign-mobile-filter-drawer.tsx"
  - "apps/web/src/features/drive-view/views/mobile/drive-redesign-mobile-item-sheet.tsx"
  - "apps/web/src/features/drive-view/views/mobile/drive-redesign-mobile-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-project-inline-view.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-grid.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-list.tsx"
  - "apps/web/src/features/drive-view/views/redesign/drive-redesign-sidebar.tsx"
  - "apps/web/src/features/drive-view/views/signed-out-drive-workspace.tsx"
  - "apps/web/src/features/entity/utils/timestamp.test.ts"
  - "apps/web/src/features/entity/utils/timestamp.ts"
  - "apps/web/src/features/tasks-view/components/TaskDetail.tsx"
  - "apps/web/src/lib/core/component/DocumentBlockContainer.tsx"
  - "apps/web/src/lib/core/component/FileDisplayFailedPanel.tsx"
  - "apps/web/src/lib/core/component/FileDownload.tsx"
  - "apps/web/src/lib/core/component/file-display-copy.ts"
  - "apps/web/src/lib/core/util/createFileDownload.ts"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/src/lib/i18n/locales/en/connector-import.ts"
  - "apps/web/src/lib/i18n/locales/en/drive.ts"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
  - "apps/web/src/lib/i18n/locales/es.ts"
  - "apps/web/src/lib/i18n/locales/fi.ts"
  - "apps/web/src/lib/i18n/locales/fr.ts"
  - "apps/web/src/lib/i18n/locales/hi.ts"
  - "apps/web/src/lib/i18n/locales/id.ts"
  - "apps/web/src/lib/i18n/locales/it.ts"
  - "apps/web/src/lib/i18n/locales/ja.ts"
  - "apps/web/src/lib/i18n/locales/ko.ts"
  - "apps/web/src/lib/i18n/locales/nb.ts"
  - "apps/web/src/lib/i18n/locales/nl.ts"
  - "apps/web/src/lib/i18n/locales/pl.ts"
  - "apps/web/src/lib/i18n/locales/pt-PT.ts"
  - "apps/web/src/lib/i18n/locales/ru.ts"
  - "apps/web/src/lib/i18n/locales/sv.ts"
  - "apps/web/src/lib/i18n/locales/th.ts"
  - "apps/web/src/lib/i18n/locales/translated-from.json"
  - "apps/web/src/lib/i18n/locales/vi.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hans.ts"
  - "apps/web/src/lib/i18n/locales/zh-Hant.ts"
severity: user-facing
source: written
---

# fix(drive): show the rest of Drive in the interface language

[#1105](https://github.com/macro-inc/macro-internal/pull/1105).

## Symptom

With the interface language set to German, much of Drive stayed English. The
sidebar, header, filter menus, row menus, icon picker, file viewer, download
button, import card, phone filter drawer and row dates were all affected.

## Root cause

Drive was never walked as a whole in another language. Its code had English
literals and module constants that never went through `t()`, and English nouns
spliced into sentences ("Loading {label}…"). Many messages that did exist,
such as `drive`, `viewMenus`, `entityActions`, `entityIcons` and `video`, had
never been translated. Row dates came from date-fns English patterns, and the
phone filter drawer's default labels were English.

## Fix

Every remaining Drive literal renders through `t()`. Module labels are
getters, file viewer messages are whole sentences per file kind, and the
"Back to" label is built when it renders. Row dates use cached
`Intl.DateTimeFormat(formatLocale(), …)` formatters pinned to UTC, with the
system offset applied first. Drive's own namespaces, and the shared ones it
renders, are translated into all 20 languages and recorded in
`translated-from.json`.

## How it was found

A user report of English text in a German interface. A walk of Drive in German
on desktop and at phone width then found the rest.

## Prevention

`timestamp.test.ts` pins row dates in German and Japanese, and both cases fail
on the old code. `bun run i18n:status` shows no missing or stale message in
the namespaces this change translates. A browser test reading Drive in
another language is not added.

## Prior art

- [#13771](https://github.com/macro-inc/macro/pull/13771): Calendar translated
  one surface at a time left the header and sidebar English; translate a whole
  surface, and translate the shared messages it reads.
- [#13791](https://github.com/macro-inc/macro/pull/13791): clocks built with
  an undefined locale stayed English; pass `formatLocale()` and pin other
  locales in tests.
