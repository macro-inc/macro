import type {
  MarkDoneDelegate,
  PreparedMarkDone,
} from '@app/features/next-soup/actions/mark-done-delegate';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { setDoneOverride } from '@notifications/notification-source';
import {
  type AttentionFeedRestores,
  type HeldRestores,
  heldRestoreKeys,
  holdRestored,
  landRestored,
  NO_HELD_RESTORES,
  queueRestored,
  releaseRestored,
  sameHeldRestores,
  supersededRestores,
} from '@queries/attention-feed/attention-feed-restores';
import { createLiveAttentionFeed } from '@queries/attention-feed/live-attention-feed';
import {
  WorkFeedDocument,
  type WorkFeedPatchFieldsFragment,
  WorkFeedUpdatesDocument,
} from '@service-storage/graphql/generated/graphql';
import { type Client, stringifyDocument } from '@urql/core';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { unwrap } from 'solid-js/store';
import {
  markWorkFeedDone,
  settleWorkFeedDone,
  unmarkWorkFeedDone,
  type WorkFeedDone,
  type WorkFeedEntry,
  type WorkFeedPageState,
  type WorkFeedScope,
  withoutDoneWorkFeedEntries,
  withRestoredWorkFeedEntries,
  workFeedEntityKey,
} from '../core/work-feed';
import { encodeWorkFeedScope } from '../queries/decode';
import {
  markWorkFeedItemsDone,
  undoWorkFeedItemsDone,
} from '../queries/work-feed-mutations';
import {
  createWorkFeedQuery,
  workFeedPageVariables,
} from '../queries/work-feed-query';
import { workFeedShape } from '../queries/work-feed-shape';

export type WorkFeedOptions = {
  client: Accessor<Client>;
  /** The normalized cache holding the feed's pages, when it is available. */
  cacheHost: Accessor<Pick<CacheHost, 'readQuery' | 'writeQuery'> | undefined>;
  scope: Accessor<WorkFeedScope>;
  /** Narrows the feed's pages to one item state; live changes keep every state. */
  state: Accessor<WorkFeedPageState | undefined>;
  enabled: Accessor<boolean>;
  /** Subscribes to transport reconnects, after which changes may be missed. */
  onReconnected?: (listener: () => void) => () => void;
  /** Reconciles other notification readers after a done or undo commits. */
  revalidateNotifications?: (client: Client) => Promise<void>;
};

const workFeedCachedQuery = {
  query: stringifyDocument(WorkFeedDocument),
  operationName: 'WorkFeed',
};

/** Raw notification ids an entry's row shows, for local done overrides. */
function notificationIds(entry: WorkFeedEntry): string[] {
  const notifications = entry.entity.notifications;
  const list =
    typeof notifications === 'function' ? notifications() : notifications;
  return (list ?? []).map((notification) => notification.id);
}

/**
 * One live Home work feed. Its `markDone` delegate completes rows as feed
 * items, hiding them until their removal arrives, with undo.
 */
export function createWorkFeed(options: WorkFeedOptions) {
  // Page results so far: a held row waits for one after its reversal landed.
  const [reads, setReads] = createSignal(0);
  const query = createWorkFeedQuery({
    ...options,
    onResult: () => setReads((count) => count + 1),
  });
  const [done, setDone] = createSignal<WorkFeedDone>(new Map());
  const [restored, setRestored] = createSignal<
    AttentionFeedRestores<WorkFeedEntry>
  >(new Map());
  const loaded = () => query.data?.entries ?? [];

  const live = createLiveAttentionFeed({
    client: options.client,
    cacheHost: options.cacheHost,
    enabled: options.enabled,
    shape: workFeedShape,
    query,
    pages: {
      cachedQuery: workFeedCachedQuery,
      variables: (cursor) =>
        workFeedPageVariables(options.scope(), options.state(), cursor),
    },
    updates: {
      document: WorkFeedUpdatesDocument,
      patches: (data) => data.workFeedUpdates,
      variables: () => ({ scope: encodeWorkFeedScope(options.scope()) }),
    },
    onReconnected: options.onReconnected,
    // A done item that left the feed and returns with the reasons it
    // acknowledged was reopened, so it shows again; while it is still
    // loaded, the same revision is a change computed before the done.
    onPatches: (patches) => {
      const present = new Set(loaded().map((entry) => entry.itemId));
      const reopened = patches.flatMap((patch) => {
        if (patch.__typename !== 'WorkFeedEntryUpserted') return [];
        const { item, revision } = patch.entry;
        const acknowledged = done().get(item.id);
        return acknowledged !== undefined &&
          (acknowledged !== revision || !present.has(item.id))
          ? [item.id]
          : [];
      });
      if (reopened.length > 0) {
        setDone((current) => unmarkWorkFeedDone(current, reopened));
      }
      // A removal that arrives after an Undo's reversal was queued is newer
      // than it, so a row held from its copy goes.
      const removed = new Set(
        patches.flatMap((patch) =>
          patch.__typename === 'WorkFeedEntryRemoved' ? [patch.itemId] : []
        )
      );
      if (removed.size > 0) {
        setRestored((current) =>
          releaseRestored(
            current,
            supersededRestores(current, (_entry, itemId) => removed.has(itemId))
          )
        );
      }
    },
    onRefetched: () => {
      setDone((current) => settleWorkFeedDone(current, loaded()));
      setRestored((current) => releaseRestored(current));
    },
    surface: 'home',
  });

  // The page state is part of the filter: a row held under one state is not
  // one the feed lists under another.
  const restoreScope = () =>
    JSON.stringify([encodeWorkFeedScope(options.scope()), options.state()]);
  const held = createMemo<HeldRestores>(
    (previous) => {
      const listed = new Set(loaded().map((entry) => entry.itemId));
      return heldRestoreKeys(
        previous,
        restored(),
        restoreScope(),
        reads(),
        (itemId) => listed.has(itemId)
      );
    },
    NO_HELD_RESTORES,
    { equals: sameHeldRestores }
  );
  const entries = createMemo(() => {
    const restores = restored();
    return withRestoredWorkFeedEntries(
      withoutDoneWorkFeedEntries(loaded(), done()),
      held().held.flatMap((itemId) => {
        const entry = restores.get(itemId)?.copy;
        return entry ? [entry] : [];
      })
    );
  });
  const entriesByEntity = createMemo(
    () =>
      new Map(
        entries().map((entry) => [workFeedEntityKey(entry.entity), entry])
      )
  );

  const canComplete = (entity: EntityData) =>
    entriesByEntity().get(workFeedEntityKey(entity))?.hasAttention;

  const prepare = (
    entities: readonly EntityData[]
  ): PreparedMarkDone | undefined => {
    const targets: WorkFeedEntry[] = [];
    for (const entity of entities) {
      const entry = entriesByEntity().get(workFeedEntityKey(entity));
      if (!entry) return undefined;
      // Own work alone has nothing to acknowledge.
      if (entry.hasAttention) targets.push(entry);
    }
    if (targets.length === 0) return undefined;
    const items = targets.map(({ itemId, revision }) => ({ itemId, revision }));
    // Done leaves own work in place: those rows stay, turning read, and move
    // to their own-work time when the server's change arrives.
    // The loaded rows are a store reconciled in place, by position, so an
    // Undo keeps copies of the rows as they were when the done started.
    const leavingEntries = targets
      .filter((entry) => !entry.hasOwnWork)
      .map((entry) => structuredClone(unwrap(entry)));
    const leaving = leavingEntries.map(({ itemId, revision }) => ({
      itemId,
      revision,
    }));
    const leavingIds = leaving.map((item) => item.itemId);
    const client = options.client();
    const scope = options.scope();
    const heldUnder = restoreScope();
    // Where the latest hide's done and its reversal have got to; each hide
    // starts a new cycle.
    let cycle = 0;
    let committed = false;
    let reversedAt: number | undefined;
    let reversalQueued = false;
    let unplaced: string[] = [];
    const landReversal = async (
      patches: WorkFeedPatchFieldsFragment[],
      generation: string
    ) => {
      const landing = cycle;
      await live.applyPatches(patches, generation);
      if (landing !== cycle) return;
      const landedAt = reads();
      reversedAt = landedAt;
      setRestored((current) => landRestored(current, leavingIds, landedAt));
    };
    return {
      hide: () => {
        cycle += 1;
        committed = false;
        reversedAt = undefined;
        reversalQueued = false;
        unplaced = [];
        setRestored((current) => releaseRestored(current, leavingIds));
        setDone((current) => markWorkFeedDone(current, leaving));
        // Rows that stay read as done, and readers of the shared
        // notification source drop these notifications too.
        const restoreNotifications = setDoneOverride(
          targets.flatMap(notificationIds),
          true
        );
        return () => {
          restoreNotifications();
          // Once the done committed, a read of the feed can lack these rows
          // until the reversal is in its pages: its removal, read late, would
          // drop them again, so they show from their entries until then.
          if (committed) {
            setRestored((current) =>
              holdRestored(
                current,
                leavingEntries.flatMap((entry) =>
                  unplaced.includes(entry.itemId)
                    ? []
                    : [[entry.itemId, entry] as const]
                ),
                heldUnder,
                { queued: reversalQueued, landedAt: reversedAt }
              )
            );
          }
          setDone((current) => unmarkWorkFeedDone(current, leavingIds));
        };
      },
      // The server publishes the done to every session's live stream,
      // which removes or moves the rows; no read is needed.
      commit: async () => {
        const { undoToken } = await markWorkFeedItemsDone(client, items);
        committed = true;
        fireAndForget(options.revalidateNotifications?.(client), 'home');
        return {
          undo: async () => {
            const generation = cacheSessionGeneration.capture();
            let patches: WorkFeedPatchFieldsFragment[];
            try {
              patches = await undoWorkFeedItemsDone(client, undoToken, scope);
            } catch (error) {
              setRestored((current) => releaseRestored(current, leavingIds));
              throw error;
            }
            fireAndForget(options.revalidateNotifications?.(client), 'home');
            // A row the reversal did not place back in this feed is not
            // waited for.
            const placed = new Set(
              patches.flatMap((patch) =>
                patch.__typename === 'WorkFeedEntryUpserted'
                  ? [patch.entry.item.id]
                  : []
              )
            );
            unplaced = leavingIds.filter((itemId) => !placed.has(itemId));
            reversalQueued = true;
            setRestored((current) =>
              queueRestored(releaseRestored(current, unplaced), leavingIds)
            );
            // The restored places land now rather than with the stream; the
            // Undo itself does not wait for them.
            fireAndForget(landReversal(patches, generation), 'home');
          },
        };
      },
    };
  };
  const markDone: MarkDoneDelegate = { canComplete, prepare };

  return { query, entries, refetch: live.refetch, markDone };
}
