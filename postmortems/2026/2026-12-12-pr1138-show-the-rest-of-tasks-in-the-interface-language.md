---
pr: 1138
title: "fix(tasks): show the rest of Tasks in the interface language"
date: 2026-12-12
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/components/date-time-range/clock-format.ts"
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/components/gantt/gantt-bar.tsx"
  - "apps/web/src/components/gantt/gantt-chart.tsx"
  - "apps/web/src/components/gantt/gantt-context.ts"
  - "apps/web/src/components/gantt/gantt-create-area.tsx"
  - "apps/web/src/components/gantt/gantt-date.ts"
  - "apps/web/src/components/gantt/gantt-group-drag.tsx"
  - "apps/web/src/components/gantt/gantt-header.tsx"
  - "apps/web/src/components/gantt/gantt-hours.tsx"
  - "apps/web/src/components/gantt/gantt-markers.tsx"
  - "apps/web/src/components/gantt/gantt-settings.tsx"
  - "apps/web/src/components/gantt/gantt-sidebar.tsx"
  - "apps/web/src/components/gantt/gantt-time.ts"
  - "apps/web/src/components/gantt/gantt-undated-chip.tsx"
  - "apps/web/src/components/gantt/gantt-zoom-controls.tsx"
  - "apps/web/src/components/gantt/gantt.test.ts"
  - "apps/web/src/components/gantt/gantt.tsx"
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/components/ui/components/EntityComposer.tsx"
  - "apps/web/src/features/activity/queries/property-value.ts"
  - "apps/web/src/features/block-form/components/respond/respond-screens.tsx"
  - "apps/web/src/features/block-md/component/DispatchAgentMenu.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/useTaskBranchNameHotkey.ts"
  - "apps/web/src/features/database/core/table.ts"
  - "apps/web/src/features/database/core/timeline-bar.ts"
  - "apps/web/src/features/database/views/database-timeline-view.tsx"
  - "apps/web/src/features/projects/components/project-chip.tsx"
  - "apps/web/src/features/projects/components/project-collaborators.tsx"
  - "apps/web/src/features/projects/components/project-description-composer.tsx"
  - "apps/web/src/features/projects/components/project-row-menu.tsx"
  - "apps/web/src/features/projects/components/project-skeletons.tsx"
  - "apps/web/src/features/projects/components/project-task-search.tsx"
  - "apps/web/src/features/projects/components/projects-empty-state.tsx"
  - "apps/web/src/features/projects/components/rename-project-dialog.tsx"
  - "apps/web/src/features/projects/core/assignment.ts"
  - "apps/web/src/features/projects/core/group-labels.ts"
  - "apps/web/src/features/projects/core/project-saved-view.ts"
  - "apps/web/src/features/projects/primitives/create-project.ts"
  - "apps/web/src/features/projects/primitives/delete-shown-project.ts"
  - "apps/web/src/features/projects/primitives/project-collection.ts"
  - "apps/web/src/features/projects/primitives/project-gantt-rows.ts"
  - "apps/web/src/features/projects/project-attachment.tsx"
  - "apps/web/src/features/projects/project-description.tsx"
  - "apps/web/src/features/projects/project-row.tsx"
  - "apps/web/src/features/projects/project-share.tsx"
  - "apps/web/src/features/projects/project-unavailable.tsx"
  - "apps/web/src/features/projects/project-view.tsx"
  - "apps/web/src/features/projects/projects.tsx"
  - "apps/web/src/features/projects/queries/project-description.ts"
  - "apps/web/src/features/projects/views/create-project.tsx"
  - "apps/web/src/features/projects/views/mobile/project-title-menu.tsx"
  - "apps/web/src/features/projects/views/new-project-task.tsx"
  - "apps/web/src/features/projects/views/project-assignment.tsx"
  - "apps/web/src/features/projects/views/project-picker.tsx"
  - "apps/web/src/features/projects/views/project-row-menus.tsx"
  - "apps/web/src/features/projects/views/project-saved-views.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/projects-collection.tsx"
  - "apps/web/src/features/projects/views/projects-gantt.tsx"
  - "apps/web/src/features/projects/views/projects-list.tsx"
  - "apps/web/src/features/projects/views/shared/project-row-content.tsx"
  - "apps/web/src/features/projects/views/shared/project-summary.tsx"
  - "apps/web/src/features/projects/views/shared/project-tasks-empty-state.tsx"
  - "apps/web/src/features/projects/views/shared/project-title-parts.tsx"
  - "apps/web/src/features/projects/views/shared/project-workspace-layout.tsx"
  - "apps/web/src/features/property/component/AddPropertyButton.tsx"
  - "apps/web/src/features/property/component/EntityDisplayName.tsx"
  - "apps/web/src/features/property/component/EntityFilterActions.tsx"
  - "apps/web/src/features/property/component/ListPropertyValue.tsx"
  - "apps/web/src/features/property/component/NamedPhrase.test.tsx"
  - "apps/web/src/features/property/component/NamedPhrase.tsx"
  - "apps/web/src/features/property/component/ProjectLinkPill.tsx"
  - "apps/web/src/features/property/component/PropertyValuePill.tsx"
  - "apps/web/src/features/property/component/modal/CreatePropertyModal.tsx"
  - "apps/web/src/features/property/component/propertyValue/PropertyTooltip.tsx"
  - "apps/web/src/features/property/editor/PropertyEditorModal.tsx"
  - "apps/web/src/features/property/editor/entity-property-editor.tsx"
  - "apps/web/src/features/property/editor/link-property-editor.tsx"
  - "apps/web/src/features/property/editor/scalar-property-editor.tsx"
  - "apps/web/src/features/property/editor/scalar-value.ts"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineNumberEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineTextEditor.tsx"
  - "apps/web/src/features/property/editors/popover/DateEditor.tsx"
  - "apps/web/src/features/property/editors/popover/DateRangeEditor.tsx"
  - "apps/web/src/features/property/editors/popover/EntityEditor.tsx"
  - "apps/web/src/features/property/editors/popover/SelectEditor.tsx"
  - "apps/web/src/features/property/editors/popover/StartDueEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyDateSelector.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntityRow.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyOptionSelector.tsx"
  - "apps/web/src/features/property/editors/selectors/entityUtils.test.ts"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
  - "apps/web/src/features/property/editors/selectors/scoped-user-options.ts"
  - "apps/web/src/features/property/extractors/PropertyLabel.tsx"
  - "apps/web/src/features/property/extractors/PropertyText.tsx"
  - "apps/web/src/features/property/hooks/usePropertyEntityDisplay.tsx"
  - "apps/web/src/features/property/hooks/usePropertySelection.ts"
  - "apps/web/src/features/property/hooks/usePropertyUserDisplay.ts"
  - "apps/web/src/features/property/side-panel/properties/EntityCollectionProperty.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityTagsSection.tsx"
  - "apps/web/src/features/property/side-panel/properties/PropertyRowActions.tsx"
  - "apps/web/src/features/property/side-panel/properties/TaskSidePanelStatus.tsx"
  - "apps/web/src/features/property/tags/EntityRowTags.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.tsx"
  - "apps/web/src/features/property/tags/TagEditorDialog.tsx"
  - "apps/web/src/features/property/tags/TagPicker.tsx"
  - "apps/web/src/features/property/tags/TagPill.tsx"
  - "apps/web/src/features/property/tags/TagsRow.tsx"
  - "apps/web/src/features/property/tags/components/color-swatches.tsx"
  - "apps/web/src/features/property/tags/tag-picker-session.ts"
  - "apps/web/src/features/property/tags/use-tag-filter-group.tsx"
  - "apps/web/src/features/property/utils/builtInSuggestion.ts"
  - "apps/web/src/features/property/utils/date-format.ts"
  - "apps/web/src/features/property/utils/display.ts"
  - "apps/web/src/features/property/utils/entityConversion.test.ts"
  - "apps/web/src/features/property/utils/errorHandling.ts"
  - "apps/web/src/features/property/utils/formatting.test.ts"
  - "apps/web/src/features/property/utils/formatting.ts"
  - "apps/web/src/features/property/utils/linkValues.ts"
  - "apps/web/src/features/property/utils/start-due.test.ts"
  - "apps/web/src/features/property/utils/start-due.ts"
  - "apps/web/src/features/property/utils/system-labels.ts"
  - "apps/web/src/features/routines/routine-event-property.tsx"
  - "apps/web/src/features/saved-views/components/saved-view-dialog.tsx"
  - "apps/web/src/features/saved-views/core/saved-view.ts"
  - "apps/web/src/features/saved-views/primitives/create-saved-view-draft.ts"
  - "apps/web/src/features/saved-views/queries/saved-view-actions.ts"
  - "apps/web/src/features/saved-views/views/saved-view-dialogs.tsx"
  - "apps/web/src/features/task-composer/components/customer-contact-pill.tsx"
  - "apps/web/src/features/task-composer/components/title-editor.tsx"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/features/task-composer/primitives/taskCreatedToast.ts"
  - "apps/web/src/features/task-composer/views/shared/task-composer-parts.tsx"
  - "apps/web/src/features/tasks-view/components/TaskDetail.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksCreateMenu.tsx"
  - "apps/web/src/features/tasks-view/components/TasksDetailView.tsx"
  - "apps/web/src/features/tasks-view/components/TasksFilterDrawer.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "apps/web/src/features/tasks-view/components/TasksMobileControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/components/task-board-property.tsx"
  - "apps/web/src/features/tasks-view/components/task-board.tsx"
  - "apps/web/src/features/tasks-view/components/task-deadline-move-dialog.tsx"
  - "apps/web/src/features/tasks-view/components/task-due-date-range-dialog.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskGroupHeader.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskList.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListContinuationRow.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/TaskListHeader.tsx"
  - "apps/web/src/features/tasks-view/components/task-list/task-column-cells.tsx"
  - "apps/web/src/features/tasks-view/constants.ts"
  - "apps/web/src/features/tasks-view/core/task-board.ts"
  - "apps/web/src/features/tasks-view/core/task-columns.ts"
  - "apps/web/src/features/tasks-view/core/task-due-date.ts"
  - "apps/web/src/features/tasks-view/filters/task-facets.ts"
  - "apps/web/src/features/tasks-view/filters/task-people-options.tsx"
  - "apps/web/src/features/tasks-view/filters/task-saved-view.ts"
  - "apps/web/src/features/tasks-view/filters/use-task-filters.tsx"
  - "apps/web/src/features/tasks-view/primitives/create-task-board.ts"
  - "apps/web/src/features/tasks-view/primitives/create-task-saved-view-draft.ts"
  - "apps/web/src/features/tasks-view/queries/task-board-queries.ts"
  - "apps/web/src/features/tasks-view/queries/task-board.ts"
  - "apps/web/src/features/tasks-view/queries/use-tasks-query.ts"
  - "apps/web/src/features/tasks-view/subtask-composer.ts"
  - "apps/web/src/features/tasks-view/tasks-create-action.tsx"
  - "apps/web/src/features/tasks-view/tasks-gantt.tsx"
  - "apps/web/src/features/tasks-view/tasks-skeleton.tsx"
  - "apps/web/src/features/tasks-view/tasks-view-skeleton.tsx"
  - "apps/web/src/features/tasks-view/tasks-view.tsx"
  - "apps/web/src/features/tasks-view/views/task-board-view.tsx"
  - "apps/web/src/features/tasks-view/views/task-detail-pane.tsx"
  - "apps/web/src/features/tasks-view/views/task-gantt-view.tsx"
  - "apps/web/src/features/tasks-view/views/task-saved-views.tsx"
  - "apps/web/src/lib/i18n/locales/da.ts"
  - "apps/web/src/lib/i18n/locales/de.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
  - "apps/web/src/lib/i18n/locales/en/create.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
  - "apps/web/src/lib/i18n/locales/en/markdown-editor.ts"
  - "apps/web/src/lib/i18n/locales/en/saved-views.ts"
  - "apps/web/src/lib/i18n/locales/en/task-properties.ts"
  - "apps/web/src/lib/i18n/locales/en/tasks-view.ts"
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
  - "apps/web/tests/ui/i18n/menus.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: written
---

# fix(tasks): show the rest of Tasks in the interface language

[#1138](https://github.com/macro-inc/macro-internal/pull/1138).

## Symptom

With the interface language set to German, much of Tasks stayed English: the
list, board and timeline headings and controls, property editors and their
dates, filter menus, the saved view dialog, templates, the task composer,
Projects, the task detail header and the description editor's hint. Dates
with a time joined the day and time with an English comma, so Japanese read
"11月26日, 14:30".

## Root cause

Tasks was never walked as a whole in another language. Its code had English
literals and module constants that never went through `t()`, English nouns
spliced into sentences, and date and clock formatters with a hard-coded
`en-US`, no locale (the browser's language), or a literal `, ` between the day
and the time. Many keyed messages, such as much
of `tasksView`, `taskProperties`, the template messages in `create`, and the
`markdownEditor` and `dictation` namespaces, had never been translated.

## Fix

Every remaining Tasks literal renders through `t()`, with module labels as
getters and counts as plural messages. Built-in property names come from
`propertyDisplayName()`, which property search and the duplicate check also
match. The property formatters and the timeline take a locale that defaults to
`formatLocale()`, as do the compact clocks beside them, and `dateTimeSeparator`
joins a day and its time the way the locale writes it. Surfaces not translated yet, such as the database editor and
the activity feed, keep English through `UNTRANSLATED_LOCALE`, `inEnglish` and
the Gantt's `english` prop. The messages are translated into all 20 languages
and recorded in `translated-from.json`.

## How it was found

A user report of English text in a German interface. A walk of Tasks in German
on desktop and at phone width, and a Japanese spot check, then found the rest.

## Prevention

`formatting.test.ts` pins German dates and ranges, the English kept for
untranslated surfaces, and the day–time separator in German and Japanese; the
separator case fails on the old code. `start-due.test.ts` pins the date
picker's German lengths. `gantt.test.ts` pins the timeline's labels in German
and in English for English hosts.
`NamedPhrase.test.tsx` covers a styled name inside a translated phrase.
`bun run i18n:status` shows no missing or stale message in the namespaces this
change translates. A browser test reading Tasks in another language is not
added.

## Prior art

- [#1105](https://github.com/macro-inc/macro-internal/pull/1105): Drive
  translated as a whole surface, including the shared messages it renders;
  this change does the same for Tasks.
- [#13771](https://github.com/macro-inc/macro/pull/13771): Calendar translated
  one surface at a time left the header and sidebar English; translate a whole
  surface, and translate the shared messages it reads.
- [#13791](https://github.com/macro-inc/macro/pull/13791): clocks built with
  an undefined locale stayed English; pass `formatLocale()` and pin other
  locales in tests.
