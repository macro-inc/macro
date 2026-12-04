import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { UnifiedNotification } from '@notifications/types';
import {
  createLiveAttentionFeed,
  createPageWrites,
} from '@queries/attention-feed/live-attention-feed';
import {
  NotificationInboxDocument,
  type NotificationInboxQuery,
  type NotificationInboxQueryVariables,
  type NotificationInboxScopeInput,
  NotificationInboxUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import { type Client, stringifyDocument } from '@urql/core';
import {
  type Accessor,
  batch,
  createComputed,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { v7 as uuid7 } from 'uuid';
import type {
  InboxFeedSource,
  InboxScope,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';
import {
  clearHides,
  clearTakes,
  type InboxClearState,
  isClearRunning,
  withClear,
} from '../core/inbox-clear';
import { clearIncludes, type InboxClear } from '../core/inbox-filters';
import {
  compareInboxRows,
  markRows,
  type RowMarks,
  settleRowMarks,
  unmarkRevisions,
  unmarkRows,
  withoutDoneNotifications,
  withoutDoneRows,
  withSeenRows,
} from '../core/inbox-row';
import { encodeClearScope, encodeInboxScope, toInboxGroup } from './decode';
import { createInboxClears } from './inbox-clears';
import {
  type NotificationInboxGroup,
  orderInboxRows,
} from './notification-inbox-groups';
import {
  clearInbox,
  markInboxNotificationDone,
  markInboxRowsDone,
  markInboxRowsSeen,
  readInboxClears,
  undoInboxClear,
  undoInboxRowsDone,
} from './notification-inbox-mutations';
import { notificationInboxShape } from './notification-inbox-shape';

/** Entries fetched per inbox page. */
export const INBOX_PAGE_LIMIT = 50;

/** The revision of the copy of a clear held until the server's reply. */
const STAND_IN_REVISION = -1;
/**
 * How long after the read that follows a clear the inbox is read once more
 * when that read still listed rows the clear took. The replica it reads
 * usually catches up well within this.
 */
const LAGGING_READ_RECHECK_MS = 2_000;
/**
 * How many times that read is tried, each wait twice the last, while it
 * fails. If none lands, the rows show as the last read listed them: hiding
 * stays bounded.
 */
const LAGGING_READ_RECHECKS = 4;

/** A row at the revision a clear hid it at. */
type RowMark = Pick<NotificationInboxRow, 'id' | 'revision'>;

const inboxCachedQuery = {
  query: stringifyDocument(NotificationInboxDocument),
  operationName: 'NotificationInbox',
};

const isGroup = (
  group: NotificationInboxGroup | null
): group is NotificationInboxGroup => group !== null;

/** The variables of the inbox page that starts at `cursor`. */
export const inboxPageVariables = (
  scope: NotificationInboxScopeInput,
  cursor: string | null
): NotificationInboxQueryVariables => ({
  input: { scope, limit: INBOX_PAGE_LIMIT, cursor },
});

export type NotificationInboxSourceOptions = {
  /** App presentation gates, rechecked reactively; absent preserves every row. */
  includeRow?: (row: NotificationInboxRow) => boolean;
  client: Accessor<Client>;
  /** The normalized cache holding the inbox's pages, when it is available. */
  cacheHost: Accessor<Pick<CacheHost, 'readQuery' | 'writeQuery'> | undefined>;
  scope: Accessor<InboxScope>;
  enabled: Accessor<boolean>;
  /** Subscribes to transport reconnects, after which changes may be missed. */
  onReconnected?: (listener: () => void) => () => void;
  /**
   * Subscribes, under the caller's owner, to the server's hints that one of
   * the viewer's clears changed, on any device.
   */
  onClearUpdated?: (listener: (clearId: string) => void) => void;
  /**
   * Shows the done to other readers of these notifications at once, until
   * the server's change reaches them; returns the reversal.
   */
  overrideNotificationsDone?: (ids: readonly string[]) => () => void;
  /** Reconciles other notification readers after a done, undo or seen. */
  revalidateNotifications?: (client: Client) => Promise<void>;
};

/**
 * The inbox read from the server's notification inbox: its rows, kept
 * current by its live stream through the shared attention feed client. Done
 * and seen address single rows and show at once, until the server's change
 * lands.
 */
export function createNotificationInboxSource(
  options: NotificationInboxSourceOptions
): InboxFeedSource {
  const scopeInput = createMemo(() => encodeInboxScope(options.scope()));
  // A scope with no row types shows nothing, so it reads nothing.
  const enabled = () =>
    options.enabled() && options.scope().rowTypes.length > 0;

  const pageWrites = createPageWrites();
  const query = createUrqlInfiniteQuery<
    NotificationInboxQuery,
    NotificationInboxQueryVariables,
    string | null,
    { groups: NotificationInboxGroup[]; cursors: (string | null)[] }
  >(() => {
    const scope = scopeInput();
    return {
      query: NotificationInboxDocument,
      client: options.client(),
      initialPageParam: null,
      variables: (cursor) => inboxPageVariables(scope, cursor),
      getNextPageParam: (lastPage) =>
        lastPage.user.notificationInbox.nextCursor ?? undefined,
      enabled: enabled(),
      requestPolicy: 'cache-and-network',
      keepPreviousData: true,
      onResult: pageWrites.observe,
      select: ({ pages, pageParams }) => ({
        groups: pages
          .flatMap((page) => page.user.notificationInbox.entries)
          .map((entry) => toInboxGroup(entry))
          .filter(isGroup),
        cursors: [...pageParams],
      }),
    };
  });

  const [done, setDone] = createSignal<RowMarks>(new Map());
  const [seen, setSeen] = createSignal<RowMarks>(new Map());
  // Notifications done one at a time. Once the server's row no longer shows
  // one, hiding it does nothing, so it needs no settling.
  const [doneNotifications, setDoneNotifications] = createSignal<
    readonly string[]
  >([]);
  const hideNotification = (id: string, hidden: boolean) =>
    setDoneNotifications((current) =>
      hidden
        ? [...current, id]
        : current.filter((candidate) => candidate !== id)
    );
  // Every change rebuilds the pages. The rows live in a store that each read
  // reconciles into by row id, so a row the change didn't touch keeps its
  // object and a changed one updates in place: what reads them, such as an
  // open preview, reruns only for what changed.
  const [ordered, setOrdered] = createStore<NotificationInboxRow[]>([]);
  createComputed(() =>
    setOrdered(
      reconcile(orderInboxRows(query.data?.groups ?? [], !query.hasNextPage), {
        key: 'id',
        merge: true,
      })
    )
  );

  const live = createLiveAttentionFeed({
    client: options.client,
    cacheHost: options.cacheHost,
    enabled,
    shape: notificationInboxShape,
    query,
    pageWrites,
    pages: {
      cachedQuery: inboxCachedQuery,
      variables: (cursor) => inboxPageVariables(scopeInput(), cursor),
    },
    updates: {
      document: NotificationInboxUpdatesDocument,
      patches: (data) => data.notificationInboxUpdates,
      variables: () => ({ scope: scopeInput() }),
    },
    onReconnected: options.onReconnected,
    // A done row that left the inbox and returns with the revision it
    // acknowledged was reopened, so it shows again; while it is still
    // loaded, the same revision is a change computed before the done.
    onPatches: (patches) => {
      const present = new Set(ordered.map((row) => row.id));
      const reopened = patches.flatMap((patch) =>
        patch.__typename === 'NotificationInboxEntryUpserted'
          ? patch.entry.rows.flatMap((row) => {
              const acknowledged = done().get(row.id);
              return acknowledged !== undefined &&
                (acknowledged !== row.revision || !present.has(row.id))
                ? [row.id]
                : [];
            })
          : []
      );
      if (reopened.length > 0) {
        setDone((current) => unmarkRows(current, reopened));
      }
    },
    onRefetched: () => {
      setDone((current) => settleRowMarks(current, ordered));
      setSeen((current) => settleRowMarks(current, ordered));
    },
    surface: 'notifications-inbox',
  });

  // Under Unread the server drops a row once it is read. One the reader read
  // here stays listed, read, until the scope changes, so it doesn't vanish
  // while they are on it; a newer copy from the server replaces it.
  const [kept, setKept] = createSignal<readonly NotificationInboxRow[]>([]);
  createComputed(on(scopeInput, () => setKept([])));
  const listed = () => {
    const present = new Set(ordered.map((row) => row.id));
    const extra = kept().filter((row) => !present.has(row.id));
    return extra.length === 0
      ? ordered
      : [...ordered, ...extra].sort(compareInboxRows);
  };

  const revalidate = (client: Client) =>
    fireAndForget(
      options.revalidateNotifications?.(client),
      'notifications-inbox'
    );

  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });

  // The rows each clear hid as done, at the revision it hid them at, so an
  // undo, here or on another device, shows them again. A row that changed
  // since, or that the viewer marked done again, keeps its newer mark.
  const clearMarks = new Map<string, readonly RowMark[]>();
  const markForClear = (id: string, targets: readonly RowMark[]) => {
    const marks = targets.map(({ id: rowId, revision }) => ({
      id: rowId,
      revision,
    }));
    clearMarks.set(id, [...(clearMarks.get(id) ?? []), ...marks]);
    setDone((current) => markRows(current, marks));
    return marks;
  };
  const unmarkForClear = (id: string) => {
    const marked = clearMarks.get(id) ?? [];
    clearMarks.delete(id);
    setDone((current) => unmarkRevisions(current, marked));
    return marked;
  };

  // Clears whose rows stay hidden until the inbox is read after them: one
  // this tab is starting, and one that finished. Until that read lands, a
  // page or patch read while the clear was at work can still hold its rows.
  const [settling, setSettling] = createSignal<readonly InboxClearState[]>([]);
  const hideUntilRead = (clear: InboxClearState) =>
    setSettling((current) => withClear(current, clear));
  const stopHiding = (id: string) =>
    setSettling((current) => current.filter((clear) => clear.id !== id));
  const dropStandIn = (id: string) =>
    setSettling((current) =>
      current.filter(
        (clear) => clear.id !== id || clear.revision !== STAND_IN_REVISION
      )
    );
  const readAfter = async (clear: InboxClearState) => {
    await live.refetch();
    const lagging = batch(() => {
      // Undone meanwhile.
      if (!settling().some((held) => held.id === clear.id)) return [];
      // A row kept here under Unread that the clear took is done now.
      setKept((current) => current.filter((row) => !clearTakes(clear, row)));
      // The read comes from a replica that can lag the clear. What it still
      // lists of the clear's rows stays hidden as done until the inbox is
      // read once more.
      const marks = markForClear(
        clear.id,
        listed().filter((row) => clearTakes(clear, row))
      );
      stopHiding(clear.id);
      return marks;
    });
    if (lagging.length === 0) return;
    // Only a read that lands says the server kept them; after a failed one,
    // wait longer and read again.
    for (let attempt = 0; attempt < LAGGING_READ_RECHECKS; attempt++) {
      await new Promise((resolve) =>
        setTimeout(resolve, LAGGING_READ_RECHECK_MS * 2 ** attempt)
      );
      if (disposed || !clearMarks.has(clear.id)) return;
      // Still listed as it was: the server kept it.
      if (await live.refetchLanded()) break;
    }
    if (disposed || !clearMarks.has(clear.id)) return;
    setDone((current) => unmarkRevisions(current, lagging));
  };

  // Clears the server is still working through, from this device or
  // another. Their rows are hidden at once; when one ends, or is undone,
  // the inbox is read again.
  const clears = createInboxClears({
    client: options.client,
    enabled,
    onClearUpdated: options.onClearUpdated,
    onReconnected: options.onReconnected,
    onSettled: (ended) => {
      revalidate(options.client());
      if (ended?.status === 'done') {
        // In the same update that stops hiding it as at work.
        hideUntilRead(ended);
        fireAndForget(readAfter(ended), 'notifications-inbox');
        return;
      }
      // Undone or stopped, here or on another device: what it hid shows
      // again as the server has it.
      if (ended) {
        stopHiding(ended.id);
        unmarkForClear(ended.id);
      }
      fireAndForget(live.refetch(), 'notifications-inbox');
    },
  });

  const rows = createMemo(() => {
    if (options.scope().rowTypes.length === 0) return [];
    if (query.data === undefined) return undefined;
    const running = clears.running();
    const ending = settling();
    const shown = withSeenRows(
      withoutDoneNotifications(
        withoutDoneRows(listed(), done()),
        doneNotifications()
      ),
      seen()
    ).filter((row) => options.includeRow?.(row) ?? true);
    if (running.length === 0 && ending.length === 0) return shown;
    return shown.filter(
      (row) =>
        !running.some((clear) => clearHides(clear, row)) &&
        !ending.some((clear) => clearTakes(clear, row))
    );
  });

  /** Patches for a filter that has since changed would add rows it hides. */
  const applyIfCurrent = (
    scope: NotificationInboxScopeInput,
    patches: Parameters<typeof live.applyPatches>[0],
    generation: string
  ) => {
    if (scopeInput() === scope) live.applyPatches(patches, generation);
  };

  const markDone = async (targets: readonly NotificationInboxRow[]) => {
    const client = options.client();
    const ids = targets.map((row) => row.id);
    setDone((current) => markRows(current, targets));
    const restoreNotifications = options.overrideNotificationsDone?.(
      targets.flatMap((row) =>
        row.content.notifications.map((notification) => notification.id)
      )
    );
    let undoToken: string;
    try {
      ({ undoToken } = await markInboxRowsDone(client, targets));
    } catch (error) {
      restoreNotifications?.();
      setDone((current) => unmarkRows(current, ids));
      throw error;
    }
    revalidate(client);
    return {
      undo: async () => {
        // The filter may have changed since the done; restore into this one.
        const scope = scopeInput();
        const generation = cacheSessionGeneration.capture();
        const patches = await undoInboxRowsDone(client, undoToken, scope);
        restoreNotifications?.();
        setDone((current) => unmarkRows(current, ids));
        revalidate(client);
        // The restored places land now rather than with the stream.
        applyIfCurrent(scope, patches, generation);
      },
    };
  };

  const markNotificationDone = async (
    row: NotificationInboxRow,
    notification: UnifiedNotification
  ) => {
    const client = options.client();
    const scope = scopeInput();
    const generation = cacheSessionGeneration.capture();
    hideNotification(notification.id, true);
    const restoreNotifications = options.overrideNotificationsDone?.([
      notification.id,
    ]);
    let done: Awaited<ReturnType<typeof markInboxNotificationDone>>;
    try {
      done = await markInboxNotificationDone(
        client,
        row.id,
        notification.id,
        scope
      );
    } catch (error) {
      restoreNotifications?.();
      hideNotification(notification.id, false);
      throw error;
    }
    revalidate(client);
    applyIfCurrent(scope, done.patches, generation);
    return {
      undo: async () => {
        // The filter may have changed since the done; restore into this one.
        const undoScope = scopeInput();
        const undoGeneration = cacheSessionGeneration.capture();
        const patches = await undoInboxRowsDone(
          client,
          done.undoToken,
          undoScope
        );
        restoreNotifications?.();
        hideNotification(notification.id, false);
        revalidate(client);
        applyIfCurrent(undoScope, patches, undoGeneration);
      },
    };
  };

  const clear = async (request: InboxClear) => {
    // Nothing to take: every kind is hidden. A clear always names its kinds.
    if (request.rowTypes.length === 0) {
      return { count: 0, complete: true, undo: async () => {} };
    }
    const client = options.client();
    // The id makes the clear the server's from the first request: sent
    // again, or read back after a lost reply, it is the same clear.
    const clearId = uuid7();
    markForClear(
      clearId,
      (rows() ?? []).filter((row) => clearIncludes(request, row))
    );
    // Rows a page or patch brings in before the reply are hidden too, until
    // the server's copy, which says when it started, replaces this one. A
    // notification that arrives meanwhile shows with the reply.
    hideUntilRead({
      id: clearId,
      status: 'applying',
      takes: request,
      asOf: Number.POSITIVE_INFINITY,
      rows: 0,
      revision: STAND_IN_REVISION,
    });
    let cleared: Awaited<ReturnType<typeof clearInbox>>;
    try {
      cleared = await clearInbox(client, {
        clearId,
        scope: encodeClearScope({
          rowTypes: request.rowTypes,
          unreadOnly: request.unreadOnly,
        }),
        since:
          request.since === undefined
            ? null
            : new Date(request.since).toISOString(),
      });
    } catch (error) {
      // The reply may be all that was lost; the server then has the clear.
      const [started] = await readInboxClears(client, clearId).catch(() => []);
      if (!started) {
        batch(() => {
          unmarkForClear(clearId);
          stopHiding(clearId);
        });
        fireAndForget(live.refetch(), 'notifications-inbox');
        throw error;
      }
      cleared = started;
    }
    const complete = !isClearRunning(cleared.status);
    // A finished clear keeps its rows hidden until the inbox is read again,
    // which also brings up what pages past those loaded hold; one still at
    // work hides them as the server's.
    batch(() => {
      clears.observe(cleared);
      // Only the stand-in: a copy of its end may already have come.
      if (!complete) dropStandIn(clearId);
    });
    if (!complete) {
      revalidate(client);
      // Pages past those loaded may hold what moves up into view.
      fireAndForget(live.refetch(), 'notifications-inbox');
    }
    return {
      count: cleared.rows,
      complete,
      // Resolves when the server finishes: to its final count, or to
      // undefined when the clear was undone or stopped instead.
      finished: complete
        ? undefined
        : (async () => {
            const ended = await clears.settled(clearId);
            return ended?.status === 'done' ? ended.rows : undefined;
          })(),
      undo: async () => {
        // The rows come back at once; the server restores each to the state
        // it had, and stops the clear first if it is still at work.
        const held = settling().find((clear) => clear.id === clearId);
        const marked = batch(() => {
          stopHiding(clearId);
          return unmarkForClear(clearId);
        });
        let undone: Awaited<ReturnType<typeof undoInboxClear>>;
        try {
          undone = await undoInboxClear(client, clearId);
        } catch (error) {
          batch(() => {
            markForClear(clearId, marked);
            if (held) hideUntilRead(held);
          });
          if (held) fireAndForget(readAfter(held), 'notifications-inbox');
          // The undo may have reached the server with only its reply lost;
          // the clear as the server has it decides.
          fireAndForget(clears.settled(clearId), 'notifications-inbox');
          throw error;
        }
        if (!undone) {
          // The server no longer has the clear; show what it has now.
          revalidate(client);
          fireAndForget(live.refetch(), 'notifications-inbox');
          return;
        }
        // Every reply replaces the copy held while the clear was at work,
        // so its rows stop being hidden now. A finished undo reads the
        // inbox again; one still at work does when the server ends it.
        clears.observe(undone);
        if (isClearRunning(undone.status)) await clears.settled(clearId);
      },
    };
  };

  const markSeen = async (
    targets: readonly NotificationInboxRow[],
    { showSeen = true }: { showSeen?: boolean } = {}
  ) => {
    const unseen = targets.filter((row) => row.unseen);
    if (unseen.length === 0) return;
    const client = options.client();
    const ids = unseen.map((row) => row.id);
    if (showSeen) setSeen((current) => markRows(current, unseen));
    if (showSeen && options.scope().unreadOnly) {
      setKept((current) => [
        ...current.filter((row) => !ids.includes(row.id)),
        ...unseen.map((row) => ({ ...row, unseen: false })),
      ]);
    }
    try {
      const scope = scopeInput();
      const generation = cacheSessionGeneration.capture();
      const patches = await markInboxRowsSeen(client, ids, scope);
      applyIfCurrent(scope, patches, generation);
    } catch (error) {
      if (showSeen) {
        setSeen((current) => unmarkRows(current, ids));
        setKept((current) => current.filter((row) => !ids.includes(row.id)));
      }
      throw error;
    }
    revalidate(client);
  };

  return {
    rows,
    isLoading: () => enabled() && query.isLoading && !query.data,
    error: () => (enabled() ? (query.error ?? undefined) : undefined),
    hasMore: () => enabled() && query.hasNextPage && !query.error,
    isLoadingMore: () => query.isFetchingNextPage,
    loadMore: async () => {
      if (!enabled() || !query.hasNextPage || query.isFetchingNextPage) return;
      await query.fetchNextPage();
    },
    refresh: live.refetch,
    markDone,
    markNotificationDone,
    clear,
    markSeen,
  };
}
