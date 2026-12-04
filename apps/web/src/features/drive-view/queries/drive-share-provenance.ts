import { NIL_UUID } from '@app/features/soup/filters';
import { useFlowTrace } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  chainTrees,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import {
  DriveSoupShareProvenanceDocument,
  type DriveSoupShareProvenanceQuery,
  type GraphqlShareProvenanceKind,
  type SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import { ReactiveMap } from '@solid-primitives/map';
import type { Client } from '@urql/core';
import {
  type Accessor,
  batch as batchUpdates,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  type DriveShareProvenance,
  type DriveShareProvenanceKind,
  driveShareProvenanceKey,
} from '../core/drive-share-provenance';

/** Rows per request; Soup caps a client page at 500. */
const BATCH = 200;

type ProvenanceType = 'document' | 'database' | 'form' | 'project';

type Entry = { key: string; type: ProvenanceType; id: string };

/**
 * Where one row's read stands since the list was last refreshed. A row with
 * no entry has not been asked for, or was dropped from the queue because the
 * list stopped showing it; a failed row is asked for again the next time the
 * rows on screen change.
 */
type RowRead = 'queued' | 'reading' | 'answered' | 'failed';

/** A batch of rows waiting to be read, with the trace that asked for it. */
type QueuedBatch = { entries: Entry[]; context: TraceContext };

const TYPENAMES: Partial<Record<string, ProvenanceType>> = {
  GraphqlSoupDocument: 'document',
  GraphqlSoupDatabase: 'database',
  GraphqlSoupForm: 'form',
  GraphqlSoupProject: 'project',
};

function provenanceType(
  type: EntityData['type'],
  folders: boolean
): ProvenanceType | undefined {
  if (type === 'project') return folders ? type : undefined;
  return type === 'document' || type === 'database' || type === 'form'
    ? type
    : undefined;
}

function provenanceKind(
  kind: GraphqlShareProvenanceKind
): DriveShareProvenanceKind {
  switch (kind) {
    case 'DIRECT':
      return 'direct';
    case 'DM':
      return 'dm';
    case 'CHANNEL':
      return 'channel';
    case 'TEAM':
      return 'team';
  }
}

/** A Soup page of exactly the named rows, every other kind pinned to nothing. */
export function driveShareProvenanceInput(
  entries: readonly Pick<Entry, 'type' | 'id'>[]
): SoupInitialInput {
  const ids = (type: ProvenanceType) =>
    entries.flatMap((entry) => (entry.type === type ? [entry.id] : []));
  const documents = ids('document');
  const databases = ids('database');
  const forms = ids('form');
  const projects = ids('project');

  const trees: GraphqlTargetTrees = {
    asf: literalTree({ id: NIL_UUID }),
    calf: literalTree({ id: NIL_UUID }),
    callf: literalTree({ callId: NIL_UUID }),
    ccf: literalTree({ id: NIL_UUID }),
    cf: literalTree({ chatId: NIL_UUID }),
    chanf: literalTree({ channelId: NIL_UUID }),
    cthf: literalTree({ channelId: NIL_UUID }),
    ef: literalTree({ threadId: NIL_UUID }),
    fef: literalTree({ id: NIL_UUID }),
    pf:
      projects.length > 0
        ? chainTrees(
            'or',
            projects.map((id) => literalTree({ projectIdSelf: id }))
          )
        : literalTree({ projectId: NIL_UUID }),
    df: chainTrees(
      'or',
      (documents.length > 0 ? documents : [NIL_UUID]).map((id) =>
        literalTree({ id })
      )
    ),
  };
  if (databases.length > 0)
    trees.dbf = chainTrees(
      'or',
      databases.map((id) => literalTree({ id }))
    );
  if (forms.length > 0)
    trees.formf = chainTrees(
      'or',
      forms.map((id) => literalTree({ id }))
    );

  return {
    limit: entries.length,
    expand: true,
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
    filters: graphqlTargetFilters(trees),
  };
}

/** One provenance read from the server, bypassing any cache. */
export type ReadDriveShareProvenance = (
  initial: SoupInitialInput
) => Promise<{ data?: DriveSoupShareProvenanceQuery; error?: unknown }>;

/**
 * The provenance read over Soup's GraphQL client, which the feature root
 * supplies. Every read goes to the network: the labels must follow shares
 * made since the page loaded.
 */
export function graphqlDriveShareProvenanceRead(
  client: () => Pick<Client, 'query'>
): ReadDriveShareProvenance {
  return (initial) =>
    client()
      .query<DriveSoupShareProvenanceQuery>(
        DriveSoupShareProvenanceDocument,
        { input: { initial } },
        { requestPolicy: 'network-only' }
      )
      .toPromise();
}

export type DriveShareProvenanceSource = {
  byKey: Accessor<ReadonlyMap<string, DriveShareProvenance>>;
  get: (
    entity: Pick<EntityData, 'type' | 'id'>
  ) => DriveShareProvenance | undefined;
  isLoading: Accessor<boolean>;
  /** A row on screen has no answer because its last read failed. */
  hasError: Accessor<boolean>;
  /** Read every row on screen again, as a refreshed list does. */
  refresh: () => void;
};

/**
 * How each Shared with me row reached the viewer, read from Soup's
 * `shareProvenance` edge for the rows on screen. It asks only for rows it has
 * not read since the list was last refreshed, one batch at a time, so loading
 * another page reads only that page's rows. A row the viewer was not shared
 * (one they own) settles with no entry. Leaving the tab stops the reads.
 */
export function createDriveShareProvenanceSource(options: {
  enabled: Accessor<boolean>;
  entities: Accessor<readonly Pick<EntityData, 'type' | 'id'>[]>;
  read: ReadDriveShareProvenance;
  /** Also read folders' provenance; the redesign lists shared folders. */
  folders?: Accessor<boolean>;
}): DriveShareProvenanceSource {
  const [byKey, setByKey] = createSignal<
    ReadonlyMap<string, DriveShareProvenance>
  >(new Map());
  // Each row's read since the last refresh: the one record of what is
  // queued, in flight, answered or failed.
  const rows = new ReactiveMap<string, RowRead>();
  // Bumped to read every row on screen again.
  const [epoch, setEpoch] = createSignal(0);
  const flow = useFlowTrace();

  const queue: QueuedBatch[] = [];
  // Fences reads started before the last refresh or disable.
  let generation = 0;
  let draining = false;

  // One update per batch, so readers of the whole map run once per batch.
  const setRows = (
    entries: readonly Entry[],
    read: (entry: Entry) => RowRead
  ) =>
    batchUpdates(() => {
      for (const entry of entries) rows.set(entry.key, read(entry));
    });

  // Scans the rows once per batch change and shares the answer.
  const isLoading = createMemo(() => {
    for (const read of rows.values()) {
      if (read === 'queued' || read === 'reading') return true;
    }
    return false;
  });

  const isAsked = (key: string) => {
    const read = rows.get(key);
    return read === 'queued' || read === 'reading' || read === 'answered';
  };

  const wanted = createMemo<readonly Entry[]>(() => {
    if (!options.enabled()) return [];
    const entries = new Map<string, Entry>();
    for (const entity of options.entities()) {
      const type = provenanceType(entity.type, options.folders?.() ?? false);
      if (!type) continue;
      const key = driveShareProvenanceKey(type, entity.id);
      entries.set(key, { key, type, id: entity.id });
    }
    return [...entries.values()];
  });

  const fetchBatch = (batch: readonly Entry[]) =>
    Telemetry.span('drive.share_provenance', async (span) => {
      span.setAttr('drive.share_provenance.rows', batch.length);
      const result = await options.read(driveShareProvenanceInput(batch));
      if (result.error) span.error('Share provenance read failed');
      span.setAttr(
        'drive.share_provenance.returned',
        result.data?.user.soup.items.length ?? 0
      );
      return result;
    });

  const read = async (batch: readonly Entry[]) => {
    const current = generation;
    let settled = new Set<string>();
    setRows(batch, () => 'reading');
    try {
      const result = await fetchBatch(batch);
      if (current !== generation) return;
      const found = (result.data?.user.soup.items ?? []).flatMap((item) => {
        const type = TYPENAMES[item.__typename];
        const provenance = item.shareProvenance;
        if (!type || !provenance) return [];
        return [
          {
            entityType: type,
            entityId: item.id,
            kind: provenanceKind(provenance.kind),
            channelId: provenance.channelId ?? null,
            channelName: provenance.channelName ?? null,
            teamId: provenance.teamId ?? null,
            teamName: provenance.teamName ?? null,
          } satisfies DriveShareProvenance,
        ];
      });
      // A missing edge settles the row only in a whole answer, and clears
      // its label: an error can null the edge of a row that was shared.
      const answered = new Map(
        found.map((entry) => [
          driveShareProvenanceKey(entry.entityType, entry.entityId),
          entry,
        ])
      );
      settled = result.error
        ? new Set(answered.keys())
        : new Set(batch.map((entry) => entry.key));
      setByKey((previous) => {
        const next = new Map(previous);
        for (const key of settled) {
          const entry = answered.get(key);
          if (entry) next.set(key, entry);
          else next.delete(key);
        }
        return next;
      });
    } finally {
      // Read the rest again when the rows on screen next change.
      if (current === generation) {
        setRows(batch, (entry) =>
          settled.has(entry.key) ? 'answered' : 'failed'
        );
      }
    }
  };

  // One batch at a time, abandoned once the tab or the list changes.
  const drain = async () => {
    if (draining) return;
    draining = true;
    const current = generation;
    try {
      while (queue.length > 0 && current === generation) {
        const queued = queue.shift();
        if (!queued) break;
        // Skip rows the list no longer shows; they are read when they return.
        const shown = new Set(wanted().map((entry) => entry.key));
        const batch = queued.entries.filter((entry) => shown.has(entry.key));
        batchUpdates(() => {
          for (const entry of queued.entries)
            if (!shown.has(entry.key)) rows.delete(entry.key);
        });
        if (batch.length > 0) await queued.context.run(() => read(batch));
      }
    } finally {
      draining = false;
      if (queue.length > 0) fireAndForget(drain(), 'drive-share-provenance');
    }
  };

  const reset = () => {
    generation += 1;
    queue.length = 0;
    rows.clear();
  };

  createEffect(() => {
    epoch();
    if (!options.enabled()) {
      reset();
      setByKey(new Map());
      return;
    }

    // Each row's read is checked untracked: a failed read waits for the rows
    // on screen to change instead of retrying at once.
    const shown = wanted();
    const missing = untrack(() => shown.filter((entry) => !isAsked(entry.key)));
    if (missing.length === 0) return;
    // Under the Drive load while it loads; after, under whatever is active.
    const context = flow
      ? flow.run(() => Telemetry.captureContext())
      : Telemetry.captureContext();
    for (let start = 0; start < missing.length; start += BATCH) {
      const entries = missing.slice(start, start + BATCH);
      setRows(entries, () => 'queued');
      queue.push({ entries, context });
    }
    fireAndForget(drain(), 'drive-share-provenance');
  });

  onCleanup(reset);

  return {
    byKey,
    get: (entity) =>
      byKey().get(driveShareProvenanceKey(entity.type, entity.id)),
    isLoading,
    hasError: () => wanted().some((entry) => rows.get(entry.key) === 'failed'),
    refresh: () => {
      // Keep the labels on screen until their rows are read again.
      reset();
      setEpoch((value) => value + 1);
    },
  };
}
