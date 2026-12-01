import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import XIcon from '@icon/system/regular/x.svg';
import {
  type Connector,
  createConnectorCatalogSearch,
  useAddConnectorServerMutation,
  useConnectors,
  useRemoveConnectorMutation,
} from '@queries/connectors';
import { queryReadyGate } from '@queries/gate';
import { useTeammateStdioServersQuery } from '@queries/team-agents/stdio-servers';
import type { TeamAgent } from '@service-auth/team-agents';
import { Button, ConfirmDialog, cn, Dialog, Panel, Spinner } from '@ui';
import { createMemo, createSignal, For, type JSX, Show } from 'solid-js';
import {
  AgentCatalogRow,
  AgentConnectorRow,
  AgentStdioServerRow,
} from './agent-connection-rows';

function Section(props: {
  title: string;
  description?: string;
  children: JSX.Element;
}) {
  return (
    <section aria-label={props.title} class="flex flex-col gap-2">
      <div class="flex flex-col gap-0.5">
        <h3 class="text-sm font-medium text-ink">{props.title}</h3>
        <Show when={props.description}>
          <p class="text-xs text-ink-muted">{props.description}</p>
        </Show>
      </div>
      {props.children}
    </section>
  );
}

function LoadFailed(props: { message: string; onRetry: () => void }) {
  return (
    <div
      role="alert"
      class="flex flex-wrap items-center gap-2 text-sm text-ink-muted"
    >
      <span>{props.message}</span>
      <Button
        type="button"
        variant="secondary"
        size="sm"
        onClick={() => props.onRetry()}
      >
        {t('teamAgents.tryAgain')}
      </Button>
    </div>
  );
}

function Loading() {
  return (
    <div class="flex justify-center py-3">
      <Spinner size="sm" label={t('teamAgents.loadingConnections')} />
    </div>
  );
}

/** Rows on one bordered surface, as the Settings connector lists draw them. */
function RowList(props: { class?: string; children: JSX.Element }) {
  return (
    <div
      class={cn(
        'divide-y divide-edge-muted rounded-lg border border-edge-muted',
        props.class
      )}
    >
      {props.children}
    </div>
  );
}

/** What the teammate holds, each with its switch, sign-in and Remove. */
function HeldConnectors(props: {
  agent: TeamAgent;
  connectors: ReturnType<typeof useConnectors>;
  container: () => HTMLElement | undefined;
  onRemove: (connector: Connector) => void;
}) {
  return (
    <Section title={t('teamAgents.connectedApps')}>
      <Show when={props.connectors.error() && !props.connectors.ready()}>
        <LoadFailed
          message={t('teamAgents.connectionsLoadFailed')}
          onRetry={props.connectors.retry}
        />
      </Show>
      <Show when={!props.connectors.ready() && !props.connectors.error()}>
        <Loading />
      </Show>
      <Show when={props.connectors.ready()}>
        <Show
          when={props.connectors.list().length > 0}
          fallback={
            <p class="text-sm text-ink-muted">
              {t('teamAgents.noConnections')}
            </p>
          }
        >
          <RowList>
            <For each={props.connectors.list()}>
              {(connector) => (
                <AgentConnectorRow
                  agent={props.agent}
                  connector={connector}
                  container={props.container}
                  onRemove={() => props.onRemove(connector)}
                />
              )}
            </For>
          </RowList>
        </Show>
      </Show>
    </Section>
  );
}

/** Search the catalog for an app the teammate doesn't hold, and connect it. */
function CatalogSearch(props: {
  agent: TeamAgent;
  connectors: ReturnType<typeof useConnectors>;
  container: () => HTMLElement | undefined;
}) {
  // Every app it holds, in any state, is already listed above.
  const held = createMemo<ReadonlySet<string>>(
    () =>
      new Set(
        props.connectors
          .list()
          .flatMap((connector) =>
            connector.target.type === 'app' ? [connector.target.slug] : []
          )
      )
  );
  const catalog = createConnectorCatalogSearch(held);
  const search = () => catalog.search().trim();

  return (
    <Section title={t('teamAgents.findApp')}>
      <input
        type="search"
        aria-label={t('teamAgents.searchAppsLabel')}
        class="settings-input w-full"
        placeholder={t('teamAgents.searchApps')}
        value={catalog.searchInput()}
        onInput={(event) => catalog.onSearchInput(event.currentTarget.value)}
      />
      <Show when={catalog.searchInput().trim()}>
        <RowList class="max-h-64 overflow-y-auto">
          <Show
            when={!catalog.query.isError}
            fallback={
              <div class="px-3 py-3">
                <LoadFailed
                  message={t('teamAgents.catalogLoadFailed')}
                  onRetry={() =>
                    fireAndForget(
                      catalog.query.refetch(),
                      'team-agent.connections'
                    )
                  }
                />
              </div>
            }
          >
            <For each={catalog.entries()}>
              {(entry) => (
                <AgentCatalogRow
                  agent={props.agent}
                  entry={entry}
                  container={props.container}
                />
              )}
            </For>
            <Show
              when={catalog.query.isFetching && catalog.entries().length === 0}
            >
              <p class="px-3 py-3 text-center text-sm text-ink-muted">
                {t('teamAgents.loadingApps')}
              </p>
            </Show>
            <Show
              when={
                !catalog.query.isFetching &&
                catalog.entries().length === 0 &&
                search()
              }
            >
              <p class="px-3 py-3 text-center text-sm text-ink-muted">
                {t('teamAgents.noAppsFound', { search: search() })}
              </p>
            </Show>
            <Show when={catalog.query.hasNextPage}>
              <div class="px-3 py-2 text-center">
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  disabled={catalog.query.isFetchingNextPage}
                  onClick={() =>
                    fireAndForget(
                      catalog.query.fetchNextPage(),
                      'team-agent.connections'
                    )
                  }
                >
                  {t('teamAgents.loadMoreApps')}
                </Button>
              </div>
            </Show>
          </Show>
        </RowList>
      </Show>
    </Section>
  );
}

/** Add a remote MCP server by URL; it lists above, waiting for a sign-in. */
function AddServer(props: { agent: TeamAgent }) {
  const [name, setName] = createSignal('');
  const [url, setUrl] = createSignal('');
  const add = useAddConnectorServerMutation();
  const canAdd = () => !!name().trim() && !!url().trim() && !add.isPending;

  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    if (!canAdd()) return;
    // Macro reaches servers over https only; the server refuses anything else.
    if (!url().trim().toLowerCase().startsWith('https://')) {
      toast.failure(t('teamAgents.addServerNeedsHttps'));
      return;
    }
    add.mutate(
      { account: props.agent.userId, name: name().trim(), url: url().trim() },
      {
        onSuccess: () => {
          setName('');
          setUrl('');
        },
        onError: () => toast.failure(t('teamAgents.addServerFailed')),
      }
    );
  };

  return (
    <Section title={t('teamAgents.addServer')}>
      <form class="flex flex-wrap items-end gap-2" onSubmit={submit}>
        <label class="flex min-w-0 flex-1 basis-32 flex-col gap-1.5">
          <span class="text-xs text-ink-muted">
            {t('teamAgents.serverName')}
          </span>
          <input
            type="text"
            class="settings-input w-full"
            placeholder={t('teamAgents.serverNamePlaceholder')}
            value={name()}
            onInput={(event) => setName(event.currentTarget.value)}
          />
        </label>
        <label class="flex min-w-0 flex-[2] basis-48 flex-col gap-1.5">
          <span class="text-xs text-ink-muted">
            {t('teamAgents.serverUrl')}
          </span>
          <input
            type="url"
            class="settings-input w-full"
            placeholder="https://example.com/mcp"
            value={url()}
            onInput={(event) => setUrl(event.currentTarget.value)}
          />
        </label>
        <Button type="submit" variant="secondary" disabled={!canAdd()}>
          {add.isPending
            ? t('teamAgents.addingServer')
            : t('teamAgents.addServerSubmit')}
        </Button>
      </form>
    </Section>
  );
}

/** The image's local stdio servers, each with an on/off switch. */
function LocalServers(props: { agent: TeamAgent }) {
  const servers = useTeammateStdioServersQuery(() => props.agent.userId);

  return (
    <Section
      title={t('teamAgents.localServers')}
      description={t('teamAgents.localServersIntro')}
    >
      <Show
        when={queryReadyGate(servers) ? servers.data : undefined}
        fallback={
          <Show when={servers.isError} fallback={<Loading />}>
            <LoadFailed
              message={t('teamAgents.localServersLoadFailed')}
              onRetry={() =>
                fireAndForget(servers.refetch(), 'team-agent.connections')
              }
            />
          </Show>
        }
      >
        {(list) => (
          <Show
            when={list().length > 0}
            fallback={
              <p class="text-sm text-ink-muted">
                {t('teamAgents.noLocalServers', { name: props.agent.name })}
              </p>
            }
          >
            <RowList>
              <For each={list()}>
                {(server) => (
                  <AgentStdioServerRow agent={props.agent} server={server} />
                )}
              </For>
            </RowList>
          </Show>
        )}
      </Show>
    </Section>
  );
}

function AgentConnections(props: { agent: TeamAgent; onClose: () => void }) {
  const [panel, setPanel] = createSignal<HTMLElement>();
  const [toRemove, setToRemove] = createSignal<Connector>();
  const connectors = useConnectors({ account: () => props.agent.userId });
  const remove = useRemoveConnectorMutation();
  // Mount the embedded connect dialog inside this one, so its focus trap
  // lets the dialog take input.
  const container = () =>
    panel()?.closest<HTMLElement>('[role="dialog"]') ?? undefined;

  const confirmRemove = () => {
    const connector = toRemove();
    if (!connector) return;
    setToRemove(undefined);
    remove.mutate(
      { account: props.agent.userId, key: connector.key },
      {
        onError: () =>
          toast.failure(
            t('teamAgents.connectionRemoveFailed', { name: connector.name })
          ),
      }
    );
  };

  return (
    <>
      <Dialog
        open
        onOpenChange={(open) => !open && props.onClose()}
        class="w-120"
      >
        <Panel depth={2} class="max-h-[75vh] text-ink rounded-xl">
          <Panel.Header class="px-3 gap-2">
            <Dialog.CloseButton
              as={Button}
              variant="ghost"
              size="icon-sm"
              aria-label={t('common.close')}
            >
              <XIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
            </Dialog.CloseButton>
            <Dialog.Title
              as="span"
              class="text-base font-medium p-0 m-0 truncate"
            >
              {t('teamAgents.connectionsTitle', { name: props.agent.name })}
            </Dialog.Title>
          </Panel.Header>
          <Panel.Body scroll>
            <div ref={setPanel} class="flex flex-col gap-5 px-5 py-5">
              <p class="text-sm text-ink-muted">
                {t('teamAgents.connectionsIntro', { name: props.agent.name })}
              </p>
              <HeldConnectors
                agent={props.agent}
                connectors={connectors}
                container={container}
                onRemove={setToRemove}
              />
              <CatalogSearch
                agent={props.agent}
                connectors={connectors}
                container={container}
              />
              <AddServer agent={props.agent} />
              <LocalServers agent={props.agent} />
            </div>
          </Panel.Body>
        </Panel>
      </Dialog>
      <ConfirmDialog
        open={toRemove() !== undefined}
        onOpenChange={(open) => !open && setToRemove(undefined)}
        title={t('teamAgents.removeConnectionTitle', {
          name: toRemove()?.name ?? '',
        })}
        body={t('teamAgents.removeConnectionBody', { agent: props.agent.name })}
        confirmLabel={t('teamAgents.removeConnectionConfirm')}
        tone="danger"
        onConfirm={confirmRemove}
      />
    </>
  );
}

/**
 * The Connections dialog for one agent teammate: the apps and servers it
 * uses as itself, and its image's local servers. Only its inviter manages
 * them (the server answers 404 to anyone else); closed without an agent.
 */
export function AgentConnectionsDialog(props: {
  agent: TeamAgent | undefined;
  onClose: () => void;
}) {
  return (
    <Show keyed when={props.agent}>
      {(agent) => <AgentConnections agent={agent} onClose={props.onClose} />}
    </Show>
  );
}
