import { ViewBreadcrumbs, ViewShell } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { Card, cn, TabSelector } from '@ui';
import { For, type JSX, type ParentProps, Show } from 'solid-js';
import type { EntityAppearance } from '../../entity-appearance/core/appearance';
import type { ScheduleDraft } from '../core/draft';
import { triggerKind } from '../core/routine-triggers';
import { RoutineDescription } from './routine-description';
import { RoutineIcon, RoutineTile } from './routine-icon';

/**
 * The raised card a page section or step sits on, above the tray under it.
 * Callers lay out their own contents, so it drops the Card column.
 */
export function RoutineSurface(props: ParentProps<{ class?: string }>) {
  return (
    <Card variant="raised" class={cn('z-[1] block flex-row', props.class)}>
      {props.children}
    </Card>
  );
}

/**
 * The strip under a surface that holds its add action, like the tray under
 * Home's composer: inset, tucked behind the surface's bottom corners, and a
 * shade off the page. Standalone (nothing above it yet) it is a full panel.
 */
export function RoutineTray(
  props: ParentProps<{ attached: boolean; class?: string }>
) {
  return (
    <div
      class={cn(
        'relative flex min-h-12 min-w-0 items-center gap-2 bg-[color-mix(in_srgb,var(--color-panel)_99%,var(--color-ink))] px-2',
        props.attached
          ? 'mx-3 rounded-b-xl pb-1.5 pt-[calc(0.375rem+12px)]'
          : 'rounded-xl py-1.5',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

/** One setting on a surface: label and description, its control on the right. */
export function RoutineSettingRow(props: {
  label: JSX.Element;
  description?: JSX.Element;
  children?: JSX.Element;
}) {
  return (
    <div class="flex min-h-16 items-center gap-4 border-t border-edge-divider px-6 py-4 first:border-t-0 @max-[600px]/routine:px-4">
      <div class="flex min-w-0 flex-1 flex-col gap-0.5">
        <span class="text-base text-ink wrap-anywhere">{props.label}</span>
        <Show when={props.description}>
          {(description) => (
            <span class="text-sm text-ink-muted wrap-anywhere">
              {description()}
            </span>
          )}
        </Show>
      </div>
      <div class="shrink-0">{props.children}</div>
    </div>
  );
}

/** A section of the routine page: a heading and its aside over its surface. */
function RoutineSection(props: {
  label: string;
  aside?: JSX.Element;
  children: JSX.Element;
}) {
  return (
    <section aria-label={props.label} class="grid min-w-0 gap-3">
      {/* Flush with the cards' edge and the title above, one left line. */}
      <div class="flex min-h-7 flex-wrap items-center gap-x-3 gap-y-1">
        <h2 class="text-sm font-medium text-ink-muted">{props.label}</h2>
        <Show when={props.aside}>
          {(aside) => (
            <span class="ml-auto flex min-w-0 items-center gap-2 text-xs text-ink-extra-muted">
              {aside()}
            </span>
          )}
        </Show>
      </div>
      {props.children}
    </section>
  );
}

/**
 * A routine's page: its trigger, steps, connections, and settings in one
 * column, with its runs on a second tab.
 */
export function RoutineEditor(props: {
  draft: ScheduleDraft;
  mobile?: boolean;
  mobileHeader?: (props: {
    name: string;
    identityIcon?: JSX.Element;
    headerActions?: JSX.Element;
    actions?: JSX.Element;
    onBack: () => void;
  }) => JSX.Element;
  onChange: (update: (draft: ScheduleDraft) => ScheduleDraft) => void;
  disabled?: boolean;
  tab: 'settings' | 'history';
  onTab: (tab: 'settings' | 'history') => void;
  onBack: () => void;
  /** Right of the header: save state and Run now. */
  headerActions?: JSX.Element;
  /** What the routine does: its agent's instructions or its steps. */
  steps: JSX.Element;
  /** The Then heading's controls, on its line. */
  stepsAside?: JSX.Element;
  /** The Trigger surface's content: triggers and their filters. */
  triggerContent?: JSX.Element;
  /** Under the Trigger surface, in its tray: the action that adds one. */
  triggerAdd?: JSX.Element;
  /** Whether the Trigger surface has anything; without, only its tray shows. */
  hasTriggers?: boolean;
  /** Under the title: Enabled, owner, last run. */
  meta?: JSX.Element;
  /** At the right end of the meta line, e.g. Compose with agent. */
  metaAction?: JSX.Element;
  /** The Connections surface's rows; the section shows only with them. */
  connections?: JSX.Element;
  /** The Runs & notifications surface's rows. */
  settings?: JSX.Element;
  /** The Trigger heading's aside; absent before the routine exists. */
  nextRun?: string;
  /** The Runs tab's content; absent while the routine is being created. */
  history?: JSX.Element;
  showHistory?: boolean;
  /** A new routine not yet saved: no tabs or menu; `footer` saves it. */
  creating?: boolean;
  /** Below the sections, e.g. a new routine's Cancel and Create. */
  footer?: JSX.Element;
  /** Runs loaded for the Runs tab's count. */
  runCount?: number;
  /** The Runs tab's name when it shows more than runs, such as usage. */
  historyLabel?: string;
  /** The routine menu, shown right after its name. */
  actions?: JSX.Element;
  /** The icon and colour chosen for the routine; absent until it has one. */
  appearance?: EntityAppearance | null;
  /** The routine is turned off: its tile goes grey, as in the routines list. */
  off?: boolean;
  /**
   * Makes the top bar's icon a control, such as the owner's Change icon
   * button, beside the breadcrumb. Without it the icon is part of the
   * breadcrumb, which leads back to the page.
   */
  identityIcon?: (icon: JSX.Element) => JSX.Element;
  feedback?: JSX.Element;
  /** The routines this routine's runs created; absent when it created none. */
  created?: JSX.Element;
  /** Above the sections, for what the owner has to act on first. */
  notice?: JSX.Element;
}) {
  const tabs = () =>
    props.showHistory === false
      ? [{ value: 'settings', label: 'Overview', count: undefined }]
      : [
          { value: 'settings', label: 'Overview', count: undefined },
          {
            value: 'history',
            label: props.historyLabel ?? 'Runs',
            count: props.runCount,
          },
        ];
  const breadcrumbName = () =>
    props.draft.name.trim() || (props.creating ? 'New routine' : 'Untitled');
  const firstTrigger = () => {
    const first = props.draft.triggers?.[0];
    return first ? triggerKind(first) : undefined;
  };
  // The top bar draws the header tile's glyph, in the chosen colour or the
  // bar's ink, as breadcrumbs draw other items' icons.
  const icon = (size: string) => (
    <RoutineIcon
      appearance={props.appearance}
      trigger={firstTrigger()}
      class={size}
    />
  );
  return (
    <ViewBreadcrumbs.Root
      value="routine"
      onChange={(value) => {
        if (value === 'routines') props.onBack();
        else props.onTab('settings');
      }}
    >
      <ViewBreadcrumbs.Item value="routines" metadata={{}} order={0}>
        {(item) => (
          <ViewBreadcrumbs.ReturnButton
            onClick={item.onSelect}
            aria-label="Back to routines"
            tooltip="Routines"
          >
            Routines
          </ViewBreadcrumbs.ReturnButton>
        )}
      </ViewBreadcrumbs.Item>
      <ViewBreadcrumbs.Item value="routine" metadata={{}} order={1}>
        {(item) => (
          <div class="flex min-w-0 items-center">
            <Show when={props.identityIcon}>
              {(control) => control()(icon('size-4'))}
            </Show>
            <ViewBreadcrumbs.Button
              class="gap-1.5"
              isActive={item.isActive()}
              onClick={item.onSelect}
              tooltip={breadcrumbName()}
            >
              <Show when={!props.identityIcon}>{icon('size-4')}</Show>
              <span class="truncate">{breadcrumbName()}</span>
            </ViewBreadcrumbs.Button>
            <Show when={props.actions}>
              {(actions) => <div class="shrink-0">{actions()}</div>}
            </Show>
          </div>
        )}
      </ViewBreadcrumbs.Item>
      <Show when={props.mobile}>
        {props.mobileHeader?.({
          name: breadcrumbName(),
          identityIcon: props.identityIcon?.(icon('size-4')) ?? icon('size-4'),
          headerActions: props.headerActions,
          actions: props.actions,
          onBack: props.onBack,
        })}
      </Show>
      <TabSelector.Root
        value={props.tab}
        onChange={(value) => {
          if (value === 'settings' || value === 'history') props.onTab(value);
        }}
        class="@container/routine flex size-full min-h-0 min-w-0 flex-col text-ink"
      >
        <Show when={!props.mobile}>
          <ViewShell.TopBar
            class="gap-x-3 gap-y-2 touch:flex @max-[600px]/routine:h-auto @max-[600px]/routine:flex-wrap"
            aria-label="Routine toolbar"
          >
            <ViewShell.TopBarTitle class="max-w-fit @max-[600px]/routine:flex-1">
              <ViewBreadcrumbs.Outlet
                aria-label="Routine location"
                class="min-w-0 @max-[600px]/routine:flex-1"
              />
            </ViewShell.TopBarTitle>
            <Show when={!props.creating}>
              <div class="shrink-0 @max-[600px]/routine:order-last @max-[600px]/routine:w-full">
                <TabSelector class="w-fit touch:pointer-events-auto">
                  <TabSelector.List aria-label="Routine details">
                    <For each={tabs()}>
                      {(tab) => (
                        <TabSelector.Tab value={tab.value}>
                          {tab.label}
                          <Show when={tab.count}>
                            {(count) => (
                              <span
                                aria-hidden="true"
                                class="ml-1.5 tabular-nums text-ink-extra-muted"
                              >
                                {count()}
                              </span>
                            )}
                          </Show>
                        </TabSelector.Tab>
                      )}
                    </For>
                  </TabSelector.List>
                </TabSelector>
              </div>
            </Show>
            <div class="ml-auto flex shrink-0 items-center gap-2">
              {props.headerActions}
            </div>
          </ViewShell.TopBar>
        </Show>
        <Show when={props.mobile && !props.creating}>
          <div class="shrink-0 px-4 pt-3">
            <TabSelector class="w-fit">
              <TabSelector.List aria-label="Routine details">
                <For each={tabs()}>
                  {(tab) => (
                    <TabSelector.Tab value={tab.value}>
                      {tab.label}
                      <Show when={tab.count}>
                        {(count) => (
                          <span
                            aria-hidden="true"
                            class="ml-1.5 tabular-nums text-ink-extra-muted"
                          >
                            {count()}
                          </span>
                        )}
                      </Show>
                    </TabSelector.Tab>
                  )}
                </For>
              </TabSelector.List>
            </TabSelector>
          </div>
        </Show>
        <TabSelector.Panel
          value="settings"
          class="relative min-h-0 flex-1 outline-none"
        >
          <div class="size-full overflow-y-auto">
            <div class="mx-auto flex w-full max-w-[760px] flex-col gap-8 px-10 pb-18 pt-10 @max-[600px]/routine:px-4 touch:pt-6">
              <header class="flex min-w-0 flex-col gap-3">
                {/* The tile the routines list shows for it. */}
                <RoutineTile
                  appearance={props.appearance}
                  trigger={firstTrigger()}
                  off={props.off}
                  class="size-11 rounded-xl"
                  iconClass="size-5.5"
                />
                <div class="min-w-0">
                  <Show
                    when={!props.disabled}
                    fallback={
                      <h1 class="min-w-0 truncate text-[28px] font-semibold leading-[34px]">
                        {props.draft.name}
                      </h1>
                    }
                  >
                    <InlineTitleEditor
                      value={props.draft.name}
                      placeholder="Routine name"
                      ariaLabel="Routine name"
                      class="text-[28px] leading-[34px]"
                      onRename={(name) =>
                        props.onChange((draft) => ({ ...draft, name }))
                      }
                    />
                  </Show>
                </div>
                <Show
                  when={!props.disabled}
                  fallback={
                    <Show when={props.draft.description}>
                      <p class="whitespace-pre-wrap text-base text-ink-muted">
                        {props.draft.description}
                      </p>
                    </Show>
                  }
                >
                  <RoutineDescription
                    class="-mt-1.5"
                    value={props.draft.description ?? ''}
                    onChange={(description) =>
                      props.onChange((draft) => ({ ...draft, description }))
                    }
                  />
                </Show>
                <Show when={props.meta}>
                  {(meta) => (
                    <div class="flex min-w-0 flex-wrap items-center gap-x-2.5 gap-y-1 text-sm text-ink-muted">
                      {meta()}
                      <Show when={props.metaAction}>
                        {(action) => (
                          <div class="ml-auto shrink-0">{action()}</div>
                        )}
                      </Show>
                    </div>
                  )}
                </Show>
              </header>
              <Show when={props.notice}>{(notice) => notice()}</Show>
              <RoutineSection
                label="Trigger"
                aside={props.nextRun && `Next run: ${props.nextRun}`}
              >
                <fieldset
                  aria-label="Routine triggers"
                  disabled={props.disabled}
                  inert={props.disabled}
                  class="grid min-w-0"
                >
                  <Show when={props.hasTriggers !== false}>
                    <RoutineSurface class="px-6 py-5 @max-[600px]/routine:px-4">
                      {props.triggerContent}
                    </RoutineSurface>
                  </Show>
                  <Show when={props.triggerAdd}>
                    {(add) => (
                      <RoutineTray
                        attached={props.hasTriggers !== false}
                        class={
                          props.hasTriggers !== false ? '-mt-3' : undefined
                        }
                      >
                        {add()}
                      </RoutineTray>
                    )}
                  </Show>
                </fieldset>
              </RoutineSection>
              <RoutineSection label="Steps" aside={props.stepsAside}>
                {/* Each step is its own card. */}
                <fieldset
                  disabled={props.disabled}
                  inert={props.disabled}
                  class="min-w-0"
                  aria-label="Routine steps"
                >
                  {props.steps}
                </fieldset>
              </RoutineSection>
              <Show when={props.connections}>
                {(connections) => (
                  <RoutineSection
                    label="Connections"
                    aside="Apps Ask AI steps can use, on top of the agent’s own"
                  >
                    <RoutineSurface>
                      <fieldset
                        disabled={props.disabled}
                        inert={props.disabled}
                        class="min-w-0"
                        aria-label="Routine connections"
                      >
                        {connections()}
                      </fieldset>
                    </RoutineSurface>
                  </RoutineSection>
                )}
              </Show>
              <Show when={props.settings}>
                {(settings) => (
                  <RoutineSection label="Runs & notifications">
                    <RoutineSurface>{settings()}</RoutineSurface>
                  </RoutineSection>
                )}
              </Show>
              <Show when={props.created}>
                {(created) => (
                  <RoutineSection
                    label={t('subRoutines.sectionTitle')}
                    aside={t('subRoutines.sectionAside')}
                  >
                    {created()}
                  </RoutineSection>
                )}
              </Show>
              <Show when={props.feedback}>
                {(feedback) => (
                  <div class="grid gap-2 empty:hidden">{feedback()}</div>
                )}
              </Show>
              <Show when={props.footer}>
                {(footer) => (
                  <div class="flex items-center justify-end gap-2">
                    {footer()}
                  </div>
                )}
              </Show>
            </div>
          </div>
        </TabSelector.Panel>
        <TabSelector.Panel
          value="history"
          class="flex min-h-0 flex-1 flex-col overflow-hidden outline-none"
        >
          {props.history}
        </TabSelector.Panel>
      </TabSelector.Root>
    </ViewBreadcrumbs.Root>
  );
}
