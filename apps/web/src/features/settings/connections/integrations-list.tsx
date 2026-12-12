import { t } from '@app/lib/i18n';
import type { ConnectorSource } from '@queries/connectors';
import { Badge, cn, Tooltip } from '@ui';
import { type Component, For, type JSX, Show } from 'solid-js';
import { match } from 'ts-pattern';
import { settingsTarget } from '../core/settings-target';
import { type ConnectionState, StatusDot } from '../integration-ui';
import {
  type ConnectionSource,
  SourceBadge,
  type SourceSubject,
} from './connection-source';

/** Whether an integration is in use; connected rows sort to the top. */
export type IntegrationStatus = ConnectionState | 'available';

/**
 * How agents reach an integration: as tools through an MCP server (`mcp`),
 * or through the app's REST API (`api`). These are the only chips beside a
 * row's name; who provides it is the Provider column's job.
 */
export type IntegrationKind = 'mcp' | 'api';

/**
 * The badges for what a connection provides: `mcp`, `api`, or both. A
 * provider offering neither gets no badge rather than a wrong one.
 */
export function surfaceKinds(surfaces: {
  mcp: boolean;
  api: boolean;
}): IntegrationKind[] {
  const kinds: IntegrationKind[] = [];
  if (surfaces.mcp) kinds.push('mcp');
  if (surfaces.api) kinds.push('api');
  return kinds;
}

// MCP and API are proper nouns; only the tooltips are translated.
const KIND_CHIPS: Record<IntegrationKind, { label: string; title: string }> = {
  mcp: {
    label: 'MCP',
    get title() {
      return t('settingsIntegrations.kindMcpTitle');
    },
  },
  api: {
    label: 'API',
    get title() {
      return t('settingsIntegrations.kindApiTitle');
    },
  },
};

/** One row of the Integrations list. */
export type IntegrationItem = {
  id: string;
  name: string;
  /** One chip per kind, in order; none for Macro's built-in features. */
  kind?: IntegrationKind | readonly IntegrationKind[];
  icon: JSX.Element;
  /** What it does in Macro, or which accounts are connected. */
  description: string;
  status: IntegrationStatus;
  /** Overrides the status word, e.g. "Reconnect required". */
  statusLabel?: string;
  /** Lines under the description (an outage, a nudge to reconnect). */
  notices?: JSX.Element;
  /** Who serves it, when it is a connection; a third party gets a badge. */
  source?: ConnectorSource;
  /** Greyed, as an app that can't be connected now. Off rows are always. */
  muted?: boolean;
  /** Rendered in the row's trailing cell; reads its own reactive state. */
  Actions: Component;
};

function statusWord(
  status: IntegrationStatus,
  label: string | undefined
): string | undefined {
  if (label) return label;
  return match(status)
    .with('connected', () => t('settingsIntegrations.statusConnected'))
    .with('attention', () => t('settingsIntegrations.statusNeedsAttention'))
    .with('disconnected', () => t('settingsIntegrations.statusOff'))
    .with('available', () => undefined)
    .exhaustive();
}

/** Matches the name and description, ignoring case. */
export function matchesIntegration(
  item: Pick<IntegrationItem, 'name' | 'description'>,
  query: string
): boolean {
  const needle = query.trim().toLowerCase();
  if (!needle) return true;
  return [item.name, item.description].join(' ').toLowerCase().includes(needle);
}

/**
 * The list's columns. As the list narrows, provider and status drop out, and
 * their pill and dot move beside the name.
 */
function Columns(props: {
  class?: string;
  children: JSX.Element;
  role: 'row';
  /** Label the settings search reveals this row by. */
  target?: string;
}) {
  return (
    <div
      role={props.role}
      data-settings-target={settingsTarget(props.target)}
      class={cn(
        'grid items-center gap-3 grid-cols-[minmax(0,1fr)_auto]',
        '@[640px]/integrations:grid-cols-[minmax(0,1fr)_7rem_7rem_12.5rem]',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

/** The list: its header, then the rows; `after` follows them (the empty state). */
export function IntegrationsTable(props: {
  children: JSX.Element;
  after?: JSX.Element;
}) {
  return (
    <div
      role="table"
      aria-label="Integrations"
      class="@container/integrations -mx-3 flex min-w-0 flex-col"
    >
      <IntegrationsListHeader />
      <div
        role="rowgroup"
        class="flex flex-col [&>[role=row]:not(:first-child)]:border-t [&>[role=row]:not(:first-child)]:border-ink/5"
      >
        {props.children}
      </div>
      {props.after}
    </div>
  );
}

function IntegrationsListHeader() {
  return (
    <Columns
      role="row"
      class="h-8 border-b border-ink/5 px-3 text-xs font-medium text-ink-extra-muted"
    >
      <span role="columnheader">Name</span>
      <span role="columnheader" class="hidden @[640px]/integrations:block">
        Provider
      </span>
      <span role="columnheader" class="hidden @[640px]/integrations:block">
        Status
      </span>
      <span role="columnheader" class="sr-only">
        Actions
      </span>
    </Columns>
  );
}

export function IntegrationListRow(props: {
  icon: JSX.Element;
  name: string;
  /** One chip per kind, in order; none for Macro's built-in features. */
  kind?: IntegrationKind | readonly IntegrationKind[];
  description: string;
  status: IntegrationStatus;
  statusLabel?: string;
  /** Who serves it, in the Provider column (beside the name when narrow). */
  provider?: { source: ConnectionSource | undefined; subject: SourceSubject };
  /** Soften the row when the integration is paused. */
  muted?: boolean;
  /**
   * Lines under the description (an outage, a nudge to reconnect). They wrap
   * within the name cell, leaving the other cells as they are.
   */
  notices?: JSX.Element;
  children?: JSX.Element;
}) {
  const word = () => statusWord(props.status, props.statusLabel);
  const kinds = (): readonly IntegrationKind[] =>
    typeof props.kind === 'string' ? [props.kind] : (props.kind ?? []);
  const dotState = () =>
    props.status === 'available' ? undefined : props.status;
  let description!: HTMLSpanElement;
  return (
    <Columns
      role="row"
      target={props.name}
      class="min-h-14 rounded-lg px-3 py-2 text-sm not-touch:hover:bg-list-hover focus-within:bg-list-hover"
    >
      <div role="cell" class="flex min-w-0 items-center gap-3">
        <span
          aria-hidden="true"
          class={cn(
            'flex size-5 shrink-0 items-center justify-center [&_img]:size-5 [&_svg]:size-5',
            props.muted && 'opacity-50'
          )}
        >
          {props.icon}
        </span>
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
          {/* The name lines up as 6rem at most (its own width if shorter), so
              the badges wrap under it once it would show less than that, and
              it then grows to its full width or the room left. */}
          <div class="flex min-w-0 flex-wrap items-center gap-2 gap-y-1">
            <span
              class={cn(
                'min-w-0 max-w-max grow basis-24 truncate font-medium',
                props.muted ? 'text-ink-muted' : 'text-ink'
              )}
            >
              {props.name}
            </span>
            <For each={kinds()}>
              {(kind) => (
                <Badge
                  variant="outline"
                  size="xs"
                  class="shrink-0 text-ink-muted"
                  title={KIND_CHIPS[kind].title}
                  data-kind={kind}
                >
                  {KIND_CHIPS[kind].label}
                </Badge>
              )}
            </For>
            <Show when={props.provider}>
              {(provider) => (
                <span class="flex min-w-0 @[640px]/integrations:hidden">
                  <SourceBadge
                    source={provider().source}
                    subject={provider().subject}
                  />
                </span>
              )}
            </Show>
            <Show when={dotState()}>
              {(state) => (
                <span class="flex @[640px]/integrations:hidden">
                  <StatusDot state={state()} label={word()} />
                </span>
              )}
            </Show>
          </div>
          <Tooltip.Root measureTarget={() => description}>
            <Tooltip.Trigger
              as="span"
              ref={description}
              class="ph-no-capture min-w-0 truncate text-xs text-ink-extra-muted"
            >
              {props.description}
            </Tooltip.Trigger>
            <Tooltip.Portal>
              <Tooltip.Content class="ph-no-capture">
                <span class="min-w-0 wrap-anywhere">{props.description}</span>
              </Tooltip.Content>
            </Tooltip.Portal>
          </Tooltip.Root>
          {props.notices}
        </div>
      </div>
      <div role="cell" class="hidden min-w-0 @[640px]/integrations:flex">
        <Show
          when={props.provider}
          fallback={<span class="text-xs text-ink-muted">—</span>}
        >
          {(provider) => (
            <SourceBadge
              source={provider().source}
              subject={provider().subject}
            />
          )}
        </Show>
      </div>
      <div
        role="cell"
        class="hidden items-center gap-1.5 text-xs text-ink-muted @[640px]/integrations:flex"
      >
        <Show when={dotState()}>
          {(state) => <StatusDot state={state()} />}
        </Show>
        <span>{word() ?? '—'}</span>
      </div>
      <div role="cell" class="flex shrink-0 items-center justify-end gap-1">
        {props.children}
      </div>
    </Columns>
  );
}

/** Renders an item from the integration sources. */
export function IntegrationItemRow(props: { item: IntegrationItem }) {
  return (
    <IntegrationListRow
      icon={props.item.icon}
      name={props.item.name}
      kind={props.item.kind}
      description={props.item.description}
      status={props.item.status}
      statusLabel={props.item.statusLabel}
      notices={props.item.notices}
      provider={{
        source: props.item.source,
        subject: { app: props.item.name },
      }}
      muted={props.item.muted || props.item.status === 'disconnected'}
    >
      <props.item.Actions />
    </IntegrationListRow>
  );
}
