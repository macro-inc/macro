import { SearchBar } from '@app/components/view-shell';
import { toast } from '@core/component/Toast/Toast';
import { catalogProductsLine } from '@core/connectors/catalog-products';
import { connectFailureMessage } from '@core/connectors/connect-failure';
import {
  clearPendingConnectApp,
  type PendingConnectRequest,
  pendingConnectApp,
} from '@core/connectors/pendingConnect';
import { fireAndForget } from '@core/util/fireAndForget';
import PlusIcon from '@icon/system/regular/plus.svg';
import {
  appConnectorKey,
  connectConnector,
  createConnectorCatalogSearch,
  GITHUB_CONNECTOR_KEY,
  readConnectors,
  useConnectorCatalogAppsQuery,
  useConnectV2Enabled,
} from '@queries/connectors';
import { makeEventListener } from '@solid-primitives/event-listener';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  For,
  on,
  onCleanup,
  Show,
  Suspense,
} from 'solid-js';
import { GRANOLA_APP_SLUG } from '../../granola-connect/core/granola';
import { SettingsRowsSkeleton } from '../components/settings-skeletons';
import { SettingsPage } from '../primitives';
import { AddCustomMcpDialog } from './add-custom-mcp-dialog';
import { AiProviderPage } from './ai-provider';
import { CatalogRows } from './catalog-rows';
import {
  aiAppItems,
  type IntegrationItemHosts,
  useAgentProviderItem,
  useEmailItems,
  useGithubItem,
  useGranolaItem,
} from './integration-items';
import {
  type IntegrationItem,
  IntegrationItemRow,
  IntegrationsTable,
  matchesIntegration,
} from './integrations-list';
import { LeftoverRow } from './leftover-row';
import {
  type ConnectionsModel,
  CURATED_AI,
  capabilityFor,
  isCuratedAi,
  type Leftover,
  type ProviderId,
} from './model';
import { ConnectorsOutageBanner } from './outage-banner';
import {
  CATALOG_HIDDEN_SLUGS,
  CONNECT_V2_CATALOG_HIDDEN_SLUGS,
  OWN_ROW_APPS,
} from './provider-meta';
import { SlackChannelImportFlow } from './slack-channel-import/SlackChannelImportFlow';
import { useConnectionsModel } from './use-connections-model';
import {
  ConnectionsViewProvider,
  createConnectionsViewState,
  useConnectionsView,
} from './view-state';

type IntegrationsViewProps = IntegrationItemHosts & {
  initialProvider?: ProviderId;
};

export function IntegrationsView(props: IntegrationsViewProps) {
  const view = createConnectionsViewState({ provider: props.initialProvider });
  return (
    <ConnectionsViewProvider value={view}>
      <ConnectionsContent {...props} />
    </ConnectionsViewProvider>
  );
}

/**
 * Whether GitHub is connected or only switched off, by the server's answer;
 * unknown reads as not connected.
 */
async function githubAlreadyHeld(): Promise<boolean> {
  const connectors = await ResultAsync.fromPromise(readConnectors(), () => ({
    kind: 'connectors-unavailable' as const,
  }));
  return (
    connectors.isOk() &&
    connectors.value.some(
      (connector) =>
        connector.key === GITHUB_CONNECTOR_KEY &&
        (connector.status === 'connected' || connector.status === 'disabled')
    )
  );
}

/**
 * What users know a requested app as: the catalog name the request carries,
 * a featured app's title, and only failing both its slug.
 */
function appName(requested: PendingConnectRequest): string {
  if (requested.name) return requested.name;
  return isCuratedAi(requested.appSlug)
    ? CURATED_AI[requested.appSlug].title
    : requested.appSlug;
}

function ConnectionsContent(props: IntegrationsViewProps) {
  const { model, ready, error, retry } = useConnectionsModel();
  // A consent finished in the system browser leaves the page visible, so the
  // queries' visibility-based focus refetch never fires on return.
  makeEventListener(window, 'focus', retry);
  const view = useConnectionsView();
  const [importSlackChannels, setImportSlackChannels] = createSignal(false);
  // External entry points request a connector or the complete channel import flow.
  createEffect(
    on(pendingConnectApp, (requested) => {
      if (!requested) return;
      clearPendingConnectApp();
      if (requested.intent === 'import-slack-channels') {
        setImportSlackChannels(true);
        return;
      }
      fireAndForget(
        connectRequestedApp(requested.appSlug, appName(requested)),
        'connections-settings'
      );
    })
  );
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  async function connectRequestedApp(appSlug: string, name: string) {
    try {
      const key = appConnectorKey(appSlug);
      // A request to connect a GitHub that is already held means its agent
      // tools are switched off: show them instead of connecting again.
      const alreadyHeld =
        key === GITHUB_CONNECTOR_KEY && (await githubAlreadyHeld());
      // The user left Connections while the read was pending; starting
      // authorization now would navigate away from their newer work.
      if (disposed) return;
      if (alreadyHeld) {
        view.openProvider('github');
        return;
      }
      await connectConnector({ key });
    } catch (error) {
      toast.failure(
        connectFailureMessage(
          { error, key: appConnectorKey(appSlug), name },
          `Failed to connect ${name}`
        )
      );
    }
  }
  const slackConnected = () =>
    capabilityFor(model(), 'slack')?.status === 'connected';

  return (
    <Show
      when={importSlackChannels()}
      fallback={
        <Show
          when={ready() && view.provider()}
          keyed
          fallback={
            <SettingsPage
              title="Integrations"
              bodyClass="mt-6 gap-4"
              contentClass="max-w-none px-8"
            >
              <ConnectorsOutageBanner />
              <Show when={error()}>
                <div
                  role="status"
                  class="flex items-center gap-3 text-sm text-ink-muted"
                >
                  Couldn't load agent tools.
                  <Button variant="secondary" size="sm" onClick={retry}>
                    Retry
                  </Button>
                </div>
              </Show>
              <Show
                when={ready() || error()}
                fallback={<IntegrationsSkeleton />}
              >
                <Suspense fallback={<IntegrationsSkeleton />}>
                  <IntegrationsOverview
                    {...props}
                    model={model}
                    agentToolsAvailable={!error()}
                  />
                </Suspense>
              </Show>
            </SettingsPage>
          }
        >
          {(provider) => <AiProviderPage model={model()} provider={provider} />}
        </Show>
      }
    >
      <Show
        when={ready()}
        fallback={
          <SettingsRowsSkeleton label="Loading Slack connection" count={4} />
        }
      >
        <Suspense
          fallback={
            <SettingsRowsSkeleton label="Loading Slack channels" count={4} />
          }
        >
          <SlackChannelImportFlow
            connected={slackConnected()}
            onBack={() => setImportSlackChannels(false)}
          />
        </Suspense>
      </Show>
    </Show>
  );
}

function leftoverMatches(
  leftover: Leftover,
  query: string,
  products: string | undefined
): boolean {
  return matchesIntegration(
    {
      name: leftover.title,
      description:
        leftover.kind === 'server' ? leftover.subtitle : (products ?? ''),
    },
    query
  );
}

/**
 * Every integration in one list: custom MCP servers first, then those in use,
 * then the rest, then the app catalog. One search filters all of them.
 */
function IntegrationsOverview(
  props: IntegrationsViewProps & {
    model: Accessor<ConnectionsModel>;
    /** False when connector records failed to load. */
    agentToolsAvailable: boolean;
  }
) {
  const [query, setQuery] = createSignal('');
  const [addingCustom, setAddingCustom] = createSignal(false);
  const view = useConnectionsView();
  // With `connect-v2` on, the catalog the server returns is the list of
  // apps to connect: featured rows show only once held, and the rest come
  // from the catalog like any other app.
  const connectV2 = useConnectV2Enabled();
  const catalogApps = useConnectorCatalogAppsQuery();
  // On the connector service a connected app says what its grant reaches.
  const connectedProducts = (leftover: Leftover): string | undefined =>
    connectV2() && leftover.kind === 'app'
      ? catalogProductsLine(catalogApps.data?.get(leftover.appSlug))
      : undefined;
  const catalog = createConnectorCatalogSearch(() =>
    connectV2() ? CONNECT_V2_CATALOG_HIDDEN_SLUGS : CATALOG_HIDDEN_SLUGS
  );
  const search = (value: string) => {
    setQuery(value);
    catalog.onSearchInput(value);
  };

  const agentTools = [
    useAgentProviderItem(props.model, 'slack'),
    useAgentProviderItem(props.model, 'linear'),
    useAgentProviderItem(props.model, 'notion'),
  ];
  const emailItems = useEmailItems(props);
  const granola = useGranolaItem();
  const otherItems = [
    useGithubItem(props.model),
    ...agentTools,
    granola,
    ...aiAppItems(props),
  ];
  const held = (item: IntegrationItem) =>
    agentTools.includes(item)
      ? props.model().capabilities.some((row) => row.provider === item.id)
      : props
          .model()
          .leftovers.some(
            (row) => row.kind === 'app' && row.appSlug === GRANOLA_APP_SLUG
          );
  const featured = (item: IntegrationItem) =>
    agentTools.includes(item) || item === granola;
  // Agent tool rows need connector records; without them their state is unknown.
  const matching = () =>
    [...emailItems(), ...otherItems].filter(
      (item) =>
        (props.agentToolsAvailable || !agentTools.includes(item)) &&
        (!connectV2() || !featured(item) || held(item)) &&
        matchesIntegration(item, query())
    );
  const inUse = () => matching().filter((item) => item.status !== 'available');
  const available = () =>
    matching().filter((item) => item.status === 'available');
  const leftovers = () =>
    props
      .model()
      .leftovers.filter((row) =>
        leftoverMatches(row, query(), connectedProducts(row))
      );
  // Servers the user added themselves lead the list.
  const customLeftovers = () =>
    leftovers().filter((leftover) => leftover.kind === 'server');
  // An app with a row of its own above (Granola) shows only there.
  const otherLeftovers = () =>
    leftovers().filter(
      (leftover) =>
        leftover.kind === 'app' && !OWN_ROW_APPS.has(leftover.appSlug)
    );

  // Every app the user holds already has a row above.
  const alreadyHave = createMemo(
    () =>
      new Set<string>([
        ...props.model().capabilities.map((row) => row.provider),
        ...props
          .model()
          .leftovers.flatMap((leftover) =>
            leftover.kind === 'app' ? [leftover.appSlug] : []
          ),
      ])
  );
  const catalogSearched = () =>
    !catalog.query.isPlaceholderData &&
    catalog.search().trim() === query().trim();
  const catalogEntries = createMemo(() =>
    props.agentToolsAvailable
      ? catalog.entries().filter(
          (entry) =>
            !alreadyHave().has(entry.slug) &&
            // The server searched for what is typed: its matches stand (it
            // finds an app by its products and their shorthands, such as
            // "gdrive" for Google). Until then, narrow the shown page here.
            (catalogSearched() ||
              matchesIntegration(
                {
                  name: entry.name,
                  description: [
                    entry.description ?? '',
                    entry.slug,
                    ...(entry.products ?? []),
                  ].join(' '),
                },
                query()
              ))
        )
      : []
  );
  const nothingMatches = () =>
    matching().length === 0 &&
    leftovers().length === 0 &&
    catalogEntries().length === 0 &&
    !catalog.query.isFetching;

  return (
    <>
      <div class="flex items-center gap-2">
        <SearchBar
          size="sm"
          label="Search integrations"
          placeholder="Search integrations"
          value={query()}
          onValueChange={search}
          onEscape={() => search('')}
          class="min-w-0 flex-1"
        />
        <Show when={props.agentToolsAvailable}>
          <Button
            variant="secondary"
            size="md"
            onClick={() => setAddingCustom(true)}
          >
            <PlusIcon class="size-4" /> Add custom
          </Button>
        </Show>
      </div>
      <IntegrationsTable
        after={
          <Show when={nothingMatches()}>
            <p class="px-3 py-6 text-sm text-ink-muted">
              No integrations match “{query().trim()}”.
            </p>
          </Show>
        }
      >
        <For each={customLeftovers()}>
          {(leftover) => (
            <LeftoverRow
              leftover={leftover}
              connectV2={connectV2()}
              products={connectedProducts(leftover)}
            />
          )}
        </For>
        <For each={inUse()}>{(item) => <IntegrationItemRow item={item} />}</For>
        <For each={otherLeftovers()}>
          {(leftover) => (
            <LeftoverRow
              leftover={leftover}
              connectV2={connectV2()}
              products={connectedProducts(leftover)}
            />
          )}
        </For>
        <For each={available()}>
          {(item) => <IntegrationItemRow item={item} />}
        </For>
        <Show when={props.agentToolsAvailable}>
          <CatalogRows catalog={catalog} entries={catalogEntries} />
        </Show>
      </IntegrationsTable>
      <AddCustomMcpDialog
        open={addingCustom()}
        onOpenChange={setAddingCustom}
        onAdded={view.showOverview}
      />
    </>
  );
}

/** Integration cards in the page's two-column grid. */
function IntegrationsSkeleton() {
  return (
    <Skeleton.Root
      label="Loading integrations"
      class="grid grid-cols-1 gap-3 @lg:grid-cols-2"
    >
      <For each={[0, 1, 2, 3, 4, 5]}>
        {() => <Skeleton.Box radius="xl" class="h-20 w-full" />}
      </For>
    </Skeleton.Root>
  );
}
