import { useImportFlags } from '@app/features/connector-import/primitives/import-flags';
import { useInfiniteScrollSentinel } from '@app/lib/primitives/infinite-scroll-sentinel';
import { toast } from '@core/component/Toast/Toast';
import { ConnectorIcon } from '@core/connectors/ConnectorIcon';
import { catalogProductsLine } from '@core/connectors/catalog-products';
import { createConnectAction } from '@core/connectors/connect-action';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CatalogApp, ConnectorCatalogSearch } from '@queries/connectors';
import { catalogAppConnectable } from '@queries/connectors/availability';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { type Accessor, createSignal, For, Show } from 'solid-js';
import { ConnectAction } from '../integration-ui';
import { confirmThirdPartyConnect } from './connection-source';
import { connectorDescription, ImportAction } from './import-action';
import {
  type IntegrationKind,
  IntegrationListRow,
  surfaceKinds,
} from './integrations-list';
import { catalogNotices, catalogStatusLabel } from './notices';
import { RowNotices } from './row-notices';

/**
 * The badges for a catalog app: what its provider offers where the catalog
 * says (the connector service's providers), otherwise `mcp` as before.
 */
export function catalogKinds(entry: CatalogApp): IntegrationKind[] {
  return entry.surfaces ? surfaceKinds(entry.surfaces) : ['mcp'];
}

/** Catalog apps not yet connected, loading more as the list scrolls. */
export function CatalogRows(props: {
  catalog: ConnectorCatalogSearch;
  entries: Accessor<CatalogApp[]>;
}) {
  const [sentinel, setSentinel] = createSignal<HTMLDivElement>();
  const loadMore = () =>
    fireAndForget(props.catalog.query.fetchNextPage(), 'connections-settings');
  useInfiniteScrollSentinel({
    sentinel,
    hasNextPage: () =>
      props.catalog.query.hasNextPage && !props.catalog.query.isError,
    isFetchingNextPage: () => props.catalog.query.isFetching,
    fetchNextPage: loadMore,
  });

  return (
    <>
      <For each={props.entries()}>
        {(entry) => <CatalogRow entry={entry} />}
      </For>
      <Show
        when={
          props.catalog.query.isError && props.catalog.entries().length === 0
        }
      >
        <div class="flex items-center justify-center gap-3 px-3 py-6 text-sm text-ink-muted">
          Couldn't load the app catalog.
          <Button
            variant="secondary"
            size="sm"
            onClick={() => props.catalog.query.refetch()}
          >
            Retry
          </Button>
        </div>
      </Show>
      <Show when={props.catalog.incomplete()}>
        <p role="status" class="px-3 py-4 text-sm text-ink-muted">
          Some apps can't be listed right now. Try again later.
        </p>
      </Show>
      <Show when={props.catalog.query.isFetching}>
        <Skeleton.Root
          label="Loading apps"
          class="grid grid-cols-1 gap-2 px-3 py-2 @lg:grid-cols-2"
        >
          <For each={[0, 1, 2, 3]}>
            {() => <Skeleton.Box radius="xl" class="h-16 w-full" />}
          </For>
        </Skeleton.Root>
      </Show>
      <Show when={props.catalog.query.isFetchNextPageError}>
        <div class="flex items-center justify-center gap-3 py-4 text-sm text-ink-muted">
          Couldn't load more apps.
          <Button variant="secondary" size="sm" onClick={loadMore}>
            Retry
          </Button>
        </div>
      </Show>
      <Show
        when={
          props.catalog.query.hasNextPage &&
          !props.catalog.query.isFetching &&
          !props.catalog.query.isError
        }
      >
        <div ref={setSentinel} class="h-px" aria-hidden="true" />
      </Show>
    </>
  );
}

function CatalogRow(props: { entry: CatalogApp }) {
  return (
    <Show
      when={catalogAppConnectable(props.entry)}
      fallback={<NotConnectableCatalogRow entry={props.entry} />}
    >
      <AvailableCatalogRow entry={props.entry} />
    </Show>
  );
}

/**
 * An app listed that can't be connected now: greyed, no actions, with the
 * server's notices saying why.
 */
export function NotConnectableCatalogRow(props: { entry: CatalogApp }) {
  return (
    <IntegrationListRow
      icon={
        <ConnectorIcon
          appSlug={props.entry.slug}
          iconUrl={props.entry.iconUrl}
          class="size-5 grayscale"
        />
      }
      name={props.entry.name}
      kind={catalogKinds(props.entry)}
      description={
        catalogProductsLine(props.entry) ?? props.entry.description ?? ''
      }
      status="available"
      statusLabel={catalogStatusLabel(props.entry)}
      notices={
        <RowNotices
          notices={catalogNotices(props.entry)}
          app={props.entry.name}
        />
      }
      provider={{
        source: props.entry.source,
        subject: { app: props.entry.name },
      }}
      muted
    />
  );
}

function AvailableCatalogRow(props: { entry: CatalogApp }) {
  const name = () => props.entry.name;
  const flagOn = useImportFlags();
  const { connect, busy } = createConnectAction({
    key: () => props.entry.key,
    name,
    onConnected: () => toast.success(`${name()} connected`),
  });
  // A third party serving the app is said before anything is connected.
  async function connectAfterNotice() {
    const goOn = await confirmThirdPartyConnect(props.entry.source, {
      app: name(),
    });
    if (goOn) await connect();
  }

  return (
    <IntegrationListRow
      icon={
        <ConnectorIcon
          appSlug={props.entry.slug}
          iconUrl={props.entry.iconUrl}
          class="size-5"
        />
      }
      name={name()}
      kind={catalogKinds(props.entry)}
      description={
        catalogProductsLine(props.entry) ??
        connectorDescription(props.entry.slug, name(), flagOn)
      }
      status="available"
      notices={
        <RowNotices notices={catalogNotices(props.entry)} app={name()} />
      }
      provider={{ source: props.entry.source, subject: { app: name() } }}
    >
      <ImportAction appSlug={props.entry.slug} name={name()} />
      <ConnectAction
        label="Connect"
        ariaLabel={busy() ? `Connecting ${name()}` : `Connect ${name()}`}
        loading={busy()}
        onClick={() =>
          fireAndForget(connectAfterNotice(), 'connections-settings')
        }
      />
    </IntegrationListRow>
  );
}
