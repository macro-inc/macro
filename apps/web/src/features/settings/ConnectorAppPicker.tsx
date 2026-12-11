import { ConnectedAppIcon } from '@core/connectors/ConnectedAppIcon';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { catalogProductsLine } from '@core/connectors/catalog-products';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import {
  appConnectorKey,
  type CatalogApp,
  createConnectorCatalogSearch,
} from '@queries/connectors';
import { catalogAppConnectable } from '@queries/connectors/availability';
import type { AgentMcpServer } from '@service-storage/generated/schemas/agentMcpServer';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type Accessor, createMemo, For, Show } from 'solid-js';
import {
  addMcpServer,
  catalogEntryToMcpServer,
  mcpServerConnectionState,
  removeMcpServer,
} from './agentMcpServers';
import { catalogStatusLabel } from './connections/notices';
import { ConnectAction, StatusDot } from './integration-ui';
import { IntegrationRow } from './primitives';

/**
 * Picks apps from the whole connector catalog, connected or not, and shows
 * for each picked app whether the *viewer* has connected it.
 *
 * For an agent, selection is the agent's and connection is personal: a
 * teammate opening the same agent sees their own dots, because a session
 * spends the connections of whoever runs it, so an unconnected pick is not
 * an error. A routine runs as its owner and requires its apps, so the
 * routine editor refuses to save until each one is connected.
 */
export function ConnectorAppPicker(props: {
  selected: readonly AgentMcpServer[];
  onChange: (servers: AgentMcpServer[]) => void;
  /** The viewer's connected app slugs. */
  connectedSlugs: Accessor<ReadonlySet<string>>;
  /** False while the viewer's connections are still loading. */
  connectionsReady: Accessor<boolean>;
  /** Where an embedded connect dialog mounts; the enclosing dialog's content. */
  connectContainer: Accessor<HTMLElement | undefined>;
}) {
  const selectedSlugs = createMemo<ReadonlySet<string>>(
    () => new Set(props.selected.map((server) => server.app_slug))
  );
  const catalog = createConnectorCatalogSearch(selectedSlugs);
  const searching = () => catalog.searchInput().trim().length > 0;

  const pick = (entry: CatalogApp) => {
    if (!catalogAppConnectable(entry)) return;
    props.onChange(
      addMcpServer(props.selected, catalogEntryToMcpServer(entry))
    );
    catalog.onSearchInput('');
  };

  return (
    <div class="flex flex-col gap-3">
      <input
        type="search"
        aria-label="Search connectors"
        class="settings-input w-full"
        placeholder="Search all connectors…"
        value={catalog.searchInput()}
        onInput={(event) => catalog.onSearchInput(event.currentTarget.value)}
      />

      <Show when={searching()}>
        <div
          role="listbox"
          aria-label="Connector results"
          class="max-h-64 overflow-y-auto rounded-lg border border-edge-muted"
        >
          <Show when={catalog.query.isError}>
            <div class="px-4 py-4 text-center text-sm text-ink-muted">
              Couldn't load the connector catalog.
              <Button
                variant="secondary"
                size="sm"
                onClick={() => catalog.query.refetch()}
                class="ml-2"
              >
                Retry
              </Button>
            </div>
          </Show>
          <Show when={!catalog.query.isError}>
            <For each={catalog.entries()}>
              {(entry) => (
                <CatalogResult
                  entry={entry}
                  connected={props.connectedSlugs().has(entry.slug)}
                  onPick={() => pick(entry)}
                />
              )}
            </For>
            <Show
              when={catalog.query.isFetching && catalog.entries().length === 0}
            >
              <Skeleton.List label="Loading connectors" count={5} />
            </Show>
            <Show
              when={
                !catalog.query.isFetching &&
                catalog.entries().length === 0 &&
                catalog.search().trim()
              }
            >
              <div class="px-4 py-4 text-center text-sm text-ink-muted">
                No connectors found for "{catalog.search().trim()}".
              </div>
            </Show>
            <Show when={catalog.query.hasNextPage}>
              <div class="px-3 py-2 text-center">
                <Button
                  variant="secondary"
                  size="sm"
                  loading={catalog.query.isFetchingNextPage}
                  onClick={() =>
                    fireAndForget(
                      catalog.query.fetchNextPage(),
                      'agent-settings'
                    )
                  }
                >
                  Load more
                </Button>
              </div>
            </Show>
          </Show>
        </div>
      </Show>

      <Show
        when={props.selected.length > 0}
        fallback={
          <p class="text-xs text-ink-extra-muted">
            No apps selected yet. Search above to add one.
          </p>
        }
      >
        <div class="divide-y divide-edge-muted rounded-lg border border-edge-muted">
          <For each={props.selected}>
            {(server) => (
              <SelectedAppRow
                server={server}
                connectedSlugs={props.connectedSlugs}
                connectionsReady={props.connectionsReady}
                connectContainer={props.connectContainer}
                onRemove={() =>
                  props.onChange(
                    removeMcpServer(props.selected, server.app_slug)
                  )
                }
              />
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

/**
 * One search result. An app that can't be connected now is listed greyed
 * and can't be picked: an agent or routine could never use it.
 */
function CatalogResult(props: {
  entry: CatalogApp;
  connected: boolean;
  onPick: () => void;
}) {
  const unavailable = () => catalogStatusLabel(props.entry);
  return (
    <button
      type="button"
      role="option"
      aria-selected={false}
      aria-disabled={unavailable() !== undefined}
      disabled={unavailable() !== undefined}
      class="flex w-full items-center gap-3 px-3 py-2 text-left hover:bg-hover focus-visible:bg-active outline-none disabled:cursor-default disabled:opacity-60 disabled:hover:bg-transparent"
      onClick={() => props.onPick()}
    >
      <ConnectorIcon
        appSlug={props.entry.slug}
        iconUrl={props.entry.iconUrl}
        class={unavailable() ? 'size-4 grayscale' : 'size-4'}
      />
      <span class="min-w-0 flex-1">
        <span class="block truncate text-sm text-ink">{props.entry.name}</span>
        <Show
          when={catalogProductsLine(props.entry) ?? props.entry.description}
        >
          {(subtitle) => (
            <span class="block truncate text-xs text-ink-muted">
              {subtitle()}
            </span>
          )}
        </Show>
      </span>
      <Show when={unavailable()}>
        {(label) => (
          <span class="shrink-0 text-xs text-ink-muted">{label()}</span>
        )}
      </Show>
      <Show when={props.connected && !unavailable()}>
        <span class="flex items-center gap-1.5 text-xs text-ink-muted">
          <StatusDot state="connected" label="Connected" />
          Connected
        </span>
      </Show>
    </button>
  );
}

function SelectedAppRow(props: {
  server: AgentMcpServer;
  connectedSlugs: Accessor<ReadonlySet<string>>;
  connectionsReady: Accessor<boolean>;
  connectContainer: Accessor<HTMLElement | undefined>;
  onRemove: () => void;
}) {
  const state = () =>
    mcpServerConnectionState(props.server, props.connectedSlugs());
  const { connect, busy } = createConnectAction({
    key: () => appConnectorKey(props.server.app_slug),
    name: () => props.server.server_name,
    container: props.connectContainer,
  });

  return (
    <IntegrationRow
      class="px-3 py-2.5"
      icon={<ConnectedAppIcon appSlug={props.server.app_slug} class="size-5" />}
      title={props.server.server_name}
      description={props.server.app_slug}
      status={
        <Show
          when={props.connectionsReady()}
          fallback={
            <Skeleton.Root label="Loading connection">
              <Skeleton.Line size="xs" width={72} />
            </Skeleton.Root>
          }
        >
          <StatusDot
            state={state()}
            label={state() === 'connected' ? 'Connected' : 'Not connected'}
          />
        </Show>
      }
    >
      <Show when={props.connectionsReady() && state() === 'disconnected'}>
        <ConnectAction
          label="Connect"
          loading={busy()}
          onClick={() => fireAndForget(connect(), 'agent-settings')}
        />
      </Show>
      <Button
        type="button"
        variant="ghost"
        size="icon-sm"
        aria-label={`Remove ${props.server.server_name}`}
        onClick={() => props.onRemove()}
      >
        <XIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
      </Button>
    </IntegrationRow>
  );
}
