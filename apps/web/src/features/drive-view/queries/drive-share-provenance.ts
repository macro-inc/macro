import { NIL_UUID } from '@app/features/soup/filters';
import {
  readRecordsByKeys,
  selectRecords,
} from '@app/lib/graphql-cache/exchange/record-selection';
import type { CacheHost } from '@app/lib/graphql-cache/host/types';
import { useFlowTrace } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import type { EntityData } from '@entity';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  chainTrees,
  type GraphqlTargetTrees,
  graphqlTargetFilters,
  literalTree,
} from '@queries/soup/graphql/filter-ast';
import {
  type DriveShareProvenanceFieldsFragment,
  DriveShareProvenanceFieldsFragmentDoc,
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
/** Keys per cache read: the engine's record-selection cap. */
const CACHED_BATCH = 500;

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

const TYPENAME_OF: Record<ProvenanceType, string> = {
  document: 'GraphqlSoupDocument',
  database: 'GraphqlSoupDatabase',
  form: 'GraphqlSoupForm',
  project: 'GraphqlSoupProject',
};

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

/** A row's provenance, or null when the viewer was not shared it. */
function rowProvenance(
  item: DriveShareProvenanceFieldsFragment
): { key: string; provenance: DriveShareProvenance | null } | undefined {
  const type = TYPENAMES[item.__typename];
  if (!type) return;
  const key = driveShareProvenanceKey(type, item.id);
  const provenance = item.shareProvenance;
  if (!provenance) return { key, provenance: null };
  return {
    key,
    provenance: {
      entityType: type,
      entityId: item.id,
      kind: provenanceKind(provenance.kind),
      channelId: provenance.channelId ?? null,
      channelName: provenance.channelName ?? null,
      teamId: provenance.teamId ?? null,
      teamName: provenance.teamName ?? null,
    },
  };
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

/** One provenance read from the server. */
export type ReadDriveShareProvenance = (
  initial: SoupInitialInput
) => Promise<{ data?: DriveSoupShareProvenanceQuery; error?: unknown }>;

/**
 * The provenance the cache holds for the named rows, keyed as
 * `driveShareProvenanceKey`: null for a row the server answered was not
 * shared, absent for a row it never answered.
 */
export type ReadCachedDriveShareProvenance = (
  entries: readonly Pick<Entry, 'type' | 'id'>[]
) => Promise<ReadonlyMap<string, DriveShareProvenance | null>>;

/**
 * The provenance read over Soup's cached GraphQL client, which the feature
 * root supplies. Every read goes to the network, so the labels follow shares
 * made since the page loaded, and its answer lands in the normalized cache
 * for the next visit's cached read.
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

const PROVENANCE_SELECTION = selectRecords(
  DriveShareProvenanceFieldsFragmentDoc
);

/**
 * The provenance an earlier server read left in the normalized cache. The
 * engine omits a record it never stored the edge on, so a row with no
 * answer yet stays absent. No cache, or a failed read, answers nothing.
 */
export function graphqlDriveShareProvenanceCacheRead(
  host: () => Pick<CacheHost, 'readRecordsByKeys'> | undefined
): ReadCachedDriveShareProvenance {
  return async (entries) => {
    const cache = host();
    const found = new Map<string, DriveShareProvenance | null>();
    if (!cache || entries.length === 0) return found;
    const keys = entries.map(
      (entry) => `${TYPENAME_OF[entry.type]}:${entry.id}`
    );
    for (let start = 0; start < keys.length; start += CACHED_BATCH) {
      const { records } = await readRecordsByKeys(
        cache,
        PROVENANCE_SELECTION,
        keys.slice(start, start + CACHED_BATCH)
      );
      for (const { record } of records) {
        const row = rowProvenance(record);
        if (row) found.set(row.key, row.provenance);
      }
    }
    return found;
  };
}

export type DriveShareProvenanceSource = {
  byKey: Accessor<ReadonlyMap<string, DriveShareProvenance>>;
  get: (
    entity: Pick<EntityData, 'type' | 'id'>
  ) => DriveShareProvenance | undefined;
  /** A row on screen has no answer yet, from the cache or the server. */
  isLoading: Accessor<boolean>;
  /** A row on screen has no answer because its last read failed. */
  hasError: Accessor<boolean>;
  /** Read every row on screen again, as a refreshed list does. */
  refresh: () => void;
};

/**
 * How each Shared with me row reached the viewer, read from Soup's
 * `shareProvenance` edge for the rows on screen. A row shows the answer the
 * cache holds at once, and the server's when it lands: the server is read for
 * every row once per refresh, so labels follow shares made since. It asks only
 * for rows it has not read since the list was last refreshed, one batch at a
 * time, so loading another page reads only that page's rows. A row the viewer
 * was not shared (one they own) settles with no entry. Leaving the tab stops
 * the reads.
 */
export function createDriveShareProvenanceSource(options: {
  enabled: Accessor<boolean>;
  entities: Accessor<readonly Pick<EntityData, 'type' | 'id'>[]>;
  read: ReadDriveShareProvenance;
  /** What an earlier read left in the cache; none reads the server only. */
  readCached?: ReadCachedDriveShareProvenance;
  /** Also read folders' provenance; the redesign lists shared folders. */
  folders?: Accessor<boolean>;
}): DriveShareProvenanceSource {
  // Every row's latest answer, null for one not shared with the viewer. It
  // outlives a refresh, so labels stay on screen while rows are read again.
  const [answers, setAnswers] = createSignal<
    ReadonlyMap<string, DriveShareProvenance | null>
  >(new Map());
  const byKey = createMemo(() => {
    const shared = new Map<string, DriveShareProvenance>();
    for (const [key, entry] of answers()) if (entry) shared.set(key, entry);
    return shared as ReadonlyMap<string, DriveShareProvenance>;
  });
  // Each row's server read since the last refresh: the one record of what is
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

  // Scans the rows once per batch change and shares the answer: a row waits
  // only while it has no answer at all.
  const isLoading = createMemo(() => {
    const known = answers();
    for (const [key, read] of rows) {
      if ((read === 'queued' || read === 'reading') && !known.has(key))
        return true;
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

  // The cache's answers for rows the server has not answered since the last
  // refresh; a server answer that lands first wins.
  const readCached = (
    readRows: ReadCachedDriveShareProvenance,
    batch: readonly Entry[]
  ) =>
    Telemetry.span('drive.share_provenance.cached', async (span) => {
      const current = generation;
      span.setAttr('drive.share_provenance.rows', batch.length);
      const result = await catchToResult(() => readRows(batch));
      if (result.isErr()) {
        span.error('Cached share provenance read failed');
        return;
      }
      span.setAttr('drive.share_provenance.cached', result.value.size);
      if (current !== generation || result.value.size === 0) return;
      setAnswers((previous) => {
        const next = new Map(previous);
        for (const [key, entry] of result.value)
          if (rows.get(key) !== 'answered') next.set(key, entry);
        return next;
      });
    });

  const read = async (batch: readonly Entry[]) => {
    const current = generation;
    let settled = new Set<string>();
    setRows(batch, () => 'reading');
    try {
      const result = await fetchBatch(batch);
      if (current !== generation) return;
      const answered = new Map(
        (result.data?.user.soup.items ?? []).flatMap((item) => {
          const row = rowProvenance(item);
          return row ? [[row.key, row.provenance] as const] : [];
        })
      );
      // A missing edge settles the row only in a whole answer, and clears
      // its label: an error can null the edge of a row that was shared.
      settled = result.error
        ? new Set(
            [...answered].flatMap(([key, entry]) => (entry ? [key] : []))
          )
        : new Set(batch.map((entry) => entry.key));
      setAnswers((previous) => {
        const next = new Map(previous);
        for (const key of settled) next.set(key, answered.get(key) ?? null);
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
      setAnswers(new Map());
      return;
    }

    // Each row's read is checked untracked: a failed read waits for the rows
    // on screen to change instead of retrying at once.
    const shown = wanted();
    const { missing, uncached } = untrack(() => {
      const known = answers();
      const asked = shown.filter((entry) => !isAsked(entry.key));
      return {
        missing: asked,
        uncached: asked.filter((entry) => !known.has(entry.key)),
      };
    });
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
    if (options.readCached && uncached.length > 0) {
      const cached = options.readCached;
      fireAndForget(
        context.run(() => readCached(cached, uncached)),
        'drive-share-provenance-cache'
      );
    }
    fireAndForget(drain(), 'drive-share-provenance');
  });

  onCleanup(reset);

  return {
    byKey,
    get: (entity) =>
      byKey().get(driveShareProvenanceKey(entity.type, entity.id)),
    isLoading,
    hasError: () => {
      const known = answers();
      return wanted().some(
        (entry) => rows.get(entry.key) === 'failed' && !known.has(entry.key)
      );
    },
    refresh: () => {
      // Keep the labels on screen until their rows are read again.
      reset();
      setEpoch((value) => value + 1);
    },
  };
}
