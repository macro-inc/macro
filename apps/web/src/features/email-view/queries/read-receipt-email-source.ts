import {
  latestReceiptPerThread,
  type ReadReceiptActivity,
} from '@app/features/email-message/core/read-receipt';
import { createSoupRowStore } from '@app/features/soup/collection/row-store';
import {
  buildFlatSoupRows,
  createSoupLoadMoreRow,
} from '@app/features/soup/collection/rows';
import { querySnapshot } from '@app/lib/graphql-cache/exchange/live-query';
import { t } from '@app/lib/i18n';
import { type EmailEntity, isEmailEntity } from '@entity/types/entity';
import { queryReadyGate } from '@queries/gate';
import type { SoupItemsInput, SoupItemsQuery } from '@queries/soup/items';
import type { RecentReadReceiptPage } from '@service-email/generated/schemas';
import {
  type Accessor,
  createComputed,
  createMemo,
  createRoot,
  createSignal,
  indexArray,
  onCleanup,
} from 'solid-js';
import { advanceEmptyPages } from './advance-empty-pages';
import type {
  EmailDataSource,
  EmailDataSourceInput,
  EmailDataSourceItem,
  UseEmailDataSourceOptions,
} from './use-email-query';

interface ReceiptQuery<T> {
  readonly data: T | undefined;
  readonly isPending: boolean;
  readonly isLoading: boolean;
  readonly error: Error | null;
  refetch(): Promise<unknown>;
}
interface ReceiptCollection
  extends ReceiptQuery<{ pages: RecentReadReceiptPage[] }> {
  readonly isFetching: boolean;
  readonly isFetchingNextPage: boolean;
  readonly hasNextPage: boolean;
  fetchNextPage(): Promise<{ error?: Error | null }>;
}
/** Narrow data sources keep list behavior independent from the transport and app contexts. */
export interface ReadReceiptSources {
  userId: Accessor<string | undefined>;
  links: ReceiptQuery<{ links: { id: string }[] }>;
  collection(
    userId: Accessor<string | undefined>,
    inboxes: Accessor<string[]>,
    enabled: Accessor<boolean>
  ): ReceiptCollection;
  hydrate(
    input: Accessor<SoupItemsInput>,
    enabled: Accessor<boolean>
  ): Pick<
    SoupItemsQuery,
    | 'data'
    | 'isPending'
    | 'isPlaceholderData'
    | 'isFetching'
    | 'error'
    | 'refresh'
  >;
  decorate(entity: EmailEntity): EmailEntity;
  facetsReady: Accessor<boolean>;
  buildInput(ids: string[], inboxes: string[]): SoupItemsInput;
  matches(entity: EmailEntity): boolean;
}

/** Receipt order comes from the service; thread state and actions use Mail's normal rows. */
export function createReadReceiptEmailSource(
  state: EmailDataSourceInput,
  options: UseEmailDataSourceOptions,
  sources: ReadReceiptSources
): EmailDataSource {
  const { userId, links } = sources;
  const ready = sources.facetsReady;
  const active = () =>
    state.tab === 'read-receipts' && ready() && (options.enabled?.() ?? true);
  const linkIds = createMemo(() => {
    if (!queryReadyGate(links)) return [];
    return links.data.links
      .map((link) => link.id)
      .filter(
        (id) => state.inboxIds === undefined || state.inboxIds.includes(id)
      );
  });
  const collection = sources.collection(
    userId,
    linkIds,
    () => active() && queryReadyGate(links)
  );
  const pages = createMemo(() =>
    queryReadyGate(collection) ? querySnapshot(collection.data).pages : []
  );
  const hydration = indexArray(pages, (page) => {
    const ids = () => [...new Set(page().events.map((item) => item.thread_id))];
    return sources.hydrate(
      () => sources.buildInput(ids(), linkIds()),
      () => active() && ids().length > 0
    );
  });
  const activity = createMemo(() =>
    latestReceiptPerThread(
      pages().flatMap((page) =>
        page.events.map(
          (item): ReadReceiptActivity => ({
            id: item.event.id,
            threadId: item.thread_id,
            messageId: item.event.message_id,
            observedAt: item.event.observed_at,
            device: item.event.device,
            source: item.event.source,
          })
        )
      )
    )
  );
  const pending = () =>
    hydration().some(
      (query, index) =>
        pages()[index].events.length > 0 &&
        !queryReadyGate(query) &&
        !query.error
    );
  const entities = createMemo(() => {
    const byId = new Map(
      hydration().flatMap((query) =>
        queryReadyGate(query) && !query.isPlaceholderData
          ? querySnapshot(query.data)
              .entities.filter(isEmailEntity)
              .filter((entity) => sources.matches(entity))
              .map((entity) => [entity.id, entity] as const)
          : []
      )
    );
    return activity().flatMap((event) => {
      const entity = byId.get(event.threadId);
      return entity ? [sources.decorate(entity)] : [];
    });
  });
  const scope = createMemo(() =>
    JSON.stringify([
      userId(),
      active(),
      linkIds(),
      state.facets,
      state.aliasFilter,
    ])
  );
  const [disposed, setDisposed] = createSignal(false);
  onCleanup(() => setDisposed(true));
  const loadPage = async () => {
    const requestScope = scope();
    const failed = hydration().filter((query) => query.error);
    if (failed.length)
      await Promise.all(failed.map((query) => query.refresh()));
    else {
      const result = await collection.fetchNextPage();
      if (result.error) throw result.error;
    }
    // Detail navigation waits for actual hydrated rows before asking for another page.
    await new Promise<void>((resolve, reject) =>
      createRoot((dispose) => {
        createComputed(() => {
          if (disposed() || scope() !== requestScope) {
            dispose();
            resolve();
          } else if (!pending()) {
            const error = hydration().find((query) => query.error)?.error;
            entities();
            dispose();
            if (error) reject(error);
            else resolve();
          }
        });
      })
    );
  };
  const advance = advanceEmptyPages({
    scope,
    enabled: active,
    ready: () =>
      queryReadyGate(collection) &&
      !collection.isFetching &&
      !pending() &&
      !hydration().some((query) => query.error || query.isFetching),
    rows: () => entities().map((entity) => entity.id),
    hasNextPage: () => !!collection.hasNextPage,
    loadMore: loadPage,
  });
  const error = () =>
    links.error ??
    collection.error ??
    hydration().find((query) => query.error)?.error ??
    advance.error() ??
    undefined;
  const built = createMemo((): EmailDataSourceItem[] => {
    const rows: EmailDataSourceItem[] = buildFlatSoupRows(entities());
    if (collection.hasNextPage || hydration().some((query) => query.error))
      rows.push(
        createSoupLoadMoreRow({
          scopeId: 'email:read-receipts',
          label: t('emailThread.receiptsLoadMore'),
          isLoading: advance.isFetching() || pending(),
        })
      );
    return rows;
  });
  const items = createSoupRowStore(built);
  const loading = () =>
    !ready() ||
    links.isLoading ||
    (linkIds().length > 0 &&
      (collection.isLoading ||
        (entities().length === 0 && (pending() || advance.isFetching()))));
  return {
    items,
    receiptForThread: (threadId) =>
      activity().find((event) => event.threadId === threadId),
    isLoading: loading,
    isFetching: () => collection.isFetching || pending(),
    error,
    hasMore: () =>
      !!collection.hasNextPage ||
      pending() ||
      hydration().some((query) => !!query.error),
    isLoadingMore: () =>
      collection.isFetchingNextPage || pending() || advance.isFetching(),
    loadMore: advance.loadMore,
    refresh: async () => {
      advance.resetError();
      await Promise.all([
        links.refetch(),
        collection.refetch(),
        ...hydration().map((query) => query.refresh()),
      ]);
    },
  };
}
