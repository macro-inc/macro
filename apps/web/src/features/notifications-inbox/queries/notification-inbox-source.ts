import { createUrqlInfiniteQuery } from '@app/lib/urql-solid/create-urql-infinite-query';
import { fireAndForget } from '@core/util/fireAndForget';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { UnifiedNotification } from '@notifications/types';
import {
  type AttentionFeedRestores,
  type HeldRestores,
  heldRestoreKeys,
  holdRestored,
  landRestored,
  NO_HELD_RESTORES,
  releaseRestored,
  sameHeldRestores,
  supersededRestores,
} from '@queries/attention-feed/attention-feed-restores';
import { createLiveAttentionFeed } from '@queries/attention-feed/live-attention-feed';
import {
  NotificationInboxDocument,
  type NotificationInboxPatchFieldsFragment,
  type NotificationInboxQuery,
  type NotificationInboxQueryVariables,
  type NotificationInboxScopeInput,
  NotificationInboxUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import { type Client, stringifyDocument } from '@urql/core';
import {
  type Accessor,
  createComputed,
  createMemo,
  createSignal,
  on,
} from 'solid-js';
import { createStore, reconcile, unwrap } from 'solid-js/store';
import { v7 as uuid7 } from 'uuid';
import type {
  InboxFeedSource,
  InboxScope,
  NotificationInboxRow,
} from '../context/notifications-inbox-context';
import { clearHides, isClearRunning } from '../core/inbox-clear';
import { clearIncludes, type InboxClear } from '../core/inbox-filters';
import {
  compareInboxRows,
  markRows,
  type RowMarks,
  settleRowMarks,
  unmarkRows,
  withoutDoneNotifications,
  withoutDoneRows,
  withRestoredInboxRows,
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

/** A row, or one notification of a stack, that an Undo brought back. */
type RestoredInboxRow = {
  row: NotificationInboxRow;
  notificationId?: string;
  /** The entry the row was listed under, which a removal names. */
  groupId?: string;
};

/** Rows are store objects reconciled in place, so an Undo keeps a copy. */
const copyRow = (row: NotificationInboxRow): NotificationInboxRow =>
  structuredClone(unwrap(row));

/** The rows a batch places, by id. */
function placedRowIds(
  patches: readonly NotificationInboxPatchFieldsFragment[]
): Set<string> {
  return new Set(
    patches.flatMap((patch) =>
      patch.__typename === 'NotificationInboxEntryUpserted'
        ? patch.entry.rows.map((row) => row.id)
        : []
    )
  );
}

/** Entries fetched per inbox page. */
export const INBOX_PAGE_LIMIT = 50;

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

  // Page results so far: a held row waits for one after its reversal landed.
  const [reads, setReads] = createSignal(0);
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
      onResult: () => setReads((count) => count + 1),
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
  const [restored, setRestored] = createSignal<
    AttentionFeedRestores<RestoredInboxRow>
  >(new Map());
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
      // A change that arrives after an Undo's reversal was queued is newer
      // than it: what it removes is no longer held from a copy, whether its
      // whole entry or one held notification its rows leave out.
      const removedGroups = new Set<string>();
      const upsertedRows = new Map<string, Set<string>>();
      for (const patch of patches) {
        if (patch.__typename === 'NotificationInboxEntryRemoved') {
          removedGroups.add(patch.groupId);
        } else if (patch.__typename === 'NotificationInboxEntryUpserted') {
          for (const row of patch.entry.rows) {
            upsertedRows.set(
              row.id,
              new Set(row.notifications.map(({ id }) => id))
            );
          }
        }
      }
      if (removedGroups.size > 0 || upsertedRows.size > 0) {
        setRestored((current) =>
          releaseRestored(
            current,
            supersededRestores(current, (copy) => {
              if (copy.groupId !== undefined && removedGroups.has(copy.groupId))
                return true;
              const listedIds = upsertedRows.get(copy.row.id);
              return (
                copy.notificationId !== undefined &&
                listedIds !== undefined &&
                !listedIds.has(copy.notificationId)
              );
            })
          )
        );
      }
    },
    onRefetched: () => {
      setDone((current) => settleRowMarks(current, ordered));
      setSeen((current) => settleRowMarks(current, ordered));
      setRestored((current) => releaseRestored(current));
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

  // Clears the server is still working through, from this device or
  // another. Their rows are hidden at once; when one ends, or is undone,
  // the inbox is read again.
  const clears = createInboxClears({
    client: options.client,
    enabled,
    onClearUpdated: options.onClearUpdated,
    onReconnected: options.onReconnected,
    onSettled: () => {
      revalidate(options.client());
      fireAndForget(live.refetch(), 'notifications-inbox');
    },
  });

  const heldScope = () => JSON.stringify(scopeInput());
  const held = createMemo<HeldRestores>(
    (previous) => {
      const restores = restored();
      const rowsById = new Map(listed().map((row) => [row.id, row]));
      return heldRestoreKeys(
        previous,
        restores,
        heldScope(),
        reads(),
        (key) => {
          const copy = restores.get(key)?.copy;
          const row = copy && rowsById.get(copy.row.id);
          if (!row) return false;
          return (
            copy.notificationId === undefined ||
            row.content.notifications.some(
              ({ id }) => id === copy.notificationId
            )
          );
        }
      );
    },
    NO_HELD_RESTORES,
    { equals: sameHeldRestores }
  );

  const rows = createMemo(() => {
    if (query.data === undefined) return undefined;
    const running = clears.running();
    const restores = restored();
    const shown = withSeenRows(
      withoutDoneNotifications(
        withRestoredInboxRows(
          withoutDoneRows(listed(), done()),
          held().held.flatMap((key) => {
            const copy = restores.get(key)?.copy;
            return copy ? [copy] : [];
          })
        ),
        doneNotifications()
      ),
      seen()
    ).filter((row) => options.includeRow?.(row) ?? true);
    return running.length === 0
      ? shown
      : shown.filter((row) => !running.some((clear) => clearHides(clear, row)));
  });

  /** The entry a loaded row is listed under. */
  const groupOf = (rowId: string) =>
    query.data?.groups.find((group) =>
      group.rows.some((row) => row.id === rowId)
    )?.groupId;

  /** Stop holding what an Undo brought back of these rows. */
  const releaseRows = (rowIds: readonly string[]) =>
    setRestored((current) =>
      releaseRestored(
        current,
        [...current].flatMap(([key, { copy }]) =>
          rowIds.includes(copy.row.id) ? [key] : []
        )
      )
    );

  /**
   * Patches for a filter that has since changed would add rows it hides.
   * Resolves once they are in the inbox's pages, false when dropped.
   */
  const applyIfCurrent = async (
    scope: NotificationInboxScopeInput,
    patches: Parameters<typeof live.applyPatches>[0],
    generation: string
  ) => {
    if (scopeInput() !== scope) return false;
    await live.applyPatches(patches, generation);
    return true;
  };

  /** Write an Undo's reversal into the pages, then mark its holds landed. */
  const landRestore = async (
    keys: readonly string[],
    scope: NotificationInboxScopeInput,
    patches: NotificationInboxPatchFieldsFragment[],
    generation: string
  ) => {
    const applied = await applyIfCurrent(scope, patches, generation);
    const landedAt = reads();
    setRestored((current) =>
      applied
        ? landRestored(current, keys, landedAt)
        : releaseRestored(current, keys)
    );
  };

  /**
   * Show what an Undo brought back from its copies until its reversal is in
   * the inbox's pages and a read lists it again: shown earlier from the
   * pages alone, it would drop out while the done's change reaches the list.
   * Copies from another filter are not held.
   */
  const restoreUntilPlaced = (restore: {
    copies: readonly (readonly [string, RestoredInboxRow])[];
    /** The filter the done was made under. */
    doneScope: NotificationInboxScopeInput;
    /** Lifts the done's own hide. */
    reveal: () => void;
    /** The undo's filter, reply and generation. */
    scope: NotificationInboxScopeInput;
    patches: NotificationInboxPatchFieldsFragment[];
    generation: string;
  }) => {
    const { copies, patches } = restore;
    const keys = copies.map(([key]) => key);
    if (restore.scope === restore.doneScope) {
      setRestored((current) =>
        holdRestored(current, copies, JSON.stringify(restore.scope), {
          queued: true,
        })
      );
    }
    restore.reveal();
    // A row the reversal did not place back in this inbox is not waited for.
    const placed = placedRowIds(patches);
    setRestored((current) =>
      releaseRestored(
        current,
        copies.flatMap(([key, copy]) => (placed.has(copy.row.id) ? [] : [key]))
      )
    );
    // The restored places land now rather than with the stream; the Undo
    // itself does not wait for them.
    fireAndForget(
      landRestore(keys, restore.scope, patches, restore.generation),
      'notifications-inbox'
    );
  };

  const markDone = async (targets: readonly NotificationInboxRow[]) => {
    const client = options.client();
    const ids = targets.map((row) => row.id);
    const doneScope = scopeInput();
    const copies = targets.map(
      (row) =>
        [
          `row:${row.id}`,
          { row: copyRow(row), groupId: groupOf(row.id) },
        ] as const
    );
    releaseRows(ids);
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
        revalidate(client);
        restoreUntilPlaced({
          copies,
          doneScope,
          reveal: () => setDone((current) => unmarkRows(current, ids)),
          scope,
          patches,
          generation,
        });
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
    const key = `notification:${notification.id}`;
    const copy = {
      row: copyRow(row),
      notificationId: notification.id,
      groupId: groupOf(row.id),
    };
    setRestored((current) => releaseRestored(current, [key]));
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
    fireAndForget(
      applyIfCurrent(scope, done.patches, generation),
      'notifications-inbox'
    );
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
        revalidate(client);
        restoreUntilPlaced({
          copies: [[key, copy]],
          doneScope: scope,
          reveal: () => hideNotification(notification.id, false),
          scope: undoScope,
          patches,
          generation: undoGeneration,
        });
      },
    };
  };

  const clear = async (request: InboxClear) => {
    // Nothing to take: every kind is hidden. A clear always names its kinds.
    if (request.rowTypes.length === 0) {
      return { count: 0, complete: true, undo: async () => {} };
    }
    const client = options.client();
    const hidden = (rows() ?? []).filter((row) => clearIncludes(request, row));
    const hiddenIds = hidden.map((row) => row.id);
    setDone((current) => markRows(current, hidden));
    // The id makes the clear the server's from the first request: sent
    // again, or read back after a lost reply, it is the same clear.
    const clearId = uuid7();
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
        setDone((current) => unmarkRows(current, hiddenIds));
        fireAndForget(live.refetch(), 'notifications-inbox');
        throw error;
      }
      cleared = started;
    }
    const complete = !isClearRunning(cleared.status);
    if (!complete) clears.observe(cleared);
    revalidate(client);
    // Pages past those loaded may hold what moves up into view.
    fireAndForget(live.refetch(), 'notifications-inbox');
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
        setDone((current) => unmarkRows(current, hiddenIds));
        let undone: Awaited<ReturnType<typeof undoInboxClear>>;
        try {
          undone = await undoInboxClear(client, clearId);
        } catch (error) {
          setDone((current) => markRows(current, hidden));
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
      fireAndForget(
        applyIfCurrent(scope, patches, generation),
        'notifications-inbox'
      );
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
    error: () => query.error ?? undefined,
    hasMore: () => enabled() && query.hasNextPage && !query.error,
    isLoadingMore: () => query.isFetchingNextPage,
    loadMore: async () => {
      if (!query.hasNextPage || query.isFetchingNextPage) return;
      await query.fetchNextPage();
    },
    refresh: live.refetch,
    markDone,
    markNotificationDone,
    clear,
    markSeen,
  };
}
