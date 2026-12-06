import type { EntityData } from '@entity';
import type { TraceContext } from '@macro-inc/observability';
import { ReactiveMap } from '@solid-primitives/map';
import * as Context from 'effect/Context';
import * as Effect from 'effect/Effect';
import * as FiberHandle from 'effect/FiberHandle';
import * as Layer from 'effect/Layer';
import {
  type Accessor,
  batch as batchUpdates,
  createEffect,
  createMemo,
  createSignal,
  untrack,
} from 'solid-js';
import {
  CurrentDriveSpan,
  type DriveShareProvenanceAnswer,
  DriveShareProvenanceReader,
  type DriveShareProvenanceRow,
  DriveTelemetry,
} from '../context/drive-services';
import type { DriveShareProvenanceSource } from '../context/drive-source';
import {
  type DriveShareProvenance,
  driveShareProvenanceKey,
} from '../core/drive-share-provenance';
import { createDriveRuntime } from './drive-runtime';

/** Rows per request; Soup caps a client page at 500. */
const BATCH = 200;

/**
 * Where one row's read stands since the list was last refreshed. A row with
 * no entry has not been asked for, or was dropped from the queue because the
 * list stopped showing it; a failed row is asked for again the next time the
 * rows on screen change.
 */
type RowRead = 'queued' | 'reading' | 'answered' | 'failed';

/** A batch of rows waiting to be read, with the trace that asked for it. */
type QueuedBatch = {
  rows: readonly DriveShareProvenanceRow[];
  context: TraceContext;
};

function provenanceType(
  type: EntityData['type'],
  folders: boolean
): DriveShareProvenanceRow['type'] | undefined {
  if (type === 'project') return folders ? type : undefined;
  return type === 'document' || type === 'database' || type === 'form'
    ? type
    : undefined;
}

/**
 * The provenance reads of one Drive: a single fiber reads queued batches one
 * at a time. Resetting drops the queue and interrupts the read in flight, so
 * no answer asked for before a refresh lands after it. Closing the layer's
 * scope interrupts the fiber the same way.
 */
const makeShareProvenanceReads = (
  /** The keys of the rows the list shows now. */
  shown: () => ReadonlySet<string>
) =>
  Effect.gen(function* () {
    const reader = yield* DriveShareProvenanceReader;
    const telemetry = yield* DriveTelemetry;
    const runDrain = yield* FiberHandle.makeRuntime<never, never, void>();
    const [byKey, setByKey] = createSignal<
      ReadonlyMap<string, DriveShareProvenance>
    >(new Map());
    // Each row's read since the last refresh: the one record of what is
    // queued, in flight, answered or failed.
    const rows = new ReactiveMap<string, RowRead>();

    // One update per batch, so readers of the whole map run once per batch.
    const setRows = (
      batch: readonly DriveShareProvenanceRow[],
      read: (row: DriveShareProvenanceRow) => RowRead
    ) =>
      batchUpdates(() => {
        for (const row of batch) rows.set(row.key, read(row));
      });

    const settle = (
      batch: readonly DriveShareProvenanceRow[],
      answer: DriveShareProvenanceAnswer
    ) =>
      Effect.sync(() => {
        const answered = new Map(
          answer.found.map((entry) => [
            driveShareProvenanceKey(entry.entityType, entry.entityId),
            entry,
          ])
        );
        // A missing edge settles the row only in a whole answer, and clears
        // its label.
        const settled = answer.whole
          ? new Set(batch.map((row) => row.key))
          : new Set(answered.keys());
        batchUpdates(() => {
          setByKey((previous) => {
            const next = new Map(previous);
            for (const key of settled) {
              const entry = answered.get(key);
              if (entry) next.set(key, entry);
              else next.delete(key);
            }
            return next;
          });
          setRows(batch, (row) =>
            settled.has(row.key) ? 'answered' : 'failed'
          );
        });
      });

    const failed = (batch: readonly DriveShareProvenanceRow[]) =>
      Effect.sync(() => setRows(batch, () => 'failed'));

    const read = (
      batch: readonly DriveShareProvenanceRow[],
      context: TraceContext
    ) =>
      Effect.acquireUseRelease(
        Effect.sync(() =>
          telemetry.startSpan('drive.share_provenance', context)
        ),
        (span) => {
          span.setAttr('drive.share_provenance.rows', batch.length);
          return reader.read(batch).pipe(
            Effect.tap((answer) =>
              Effect.sync(() => {
                if (!answer.whole) span.error('Share provenance read failed');
                span.setAttr(
                  'drive.share_provenance.returned',
                  answer.returned
                );
              })
            ),
            Effect.tapError((error) => Effect.sync(() => span.error(error))),
            Effect.provideService(CurrentDriveSpan, span),
            Effect.flatMap((answer) => settle(batch, answer)),
            // Read them again when the rows on screen next change.
            Effect.catchTag('DriveReadError', () => failed(batch)),
            // A broken answer fails its batch, not the batches after it.
            Effect.catchDefect((defect) =>
              Effect.andThen(
                Effect.sync(() => span.error(defect)),
                failed(batch)
              )
            )
          );
        },
        (span) => Effect.sync(() => span.end())
      );

    const take = (queued: QueuedBatch) =>
      Effect.suspend(() => {
        // Skip rows the list no longer shows; they are read when they return.
        const visible = shown();
        const batch = queued.rows.filter((row) => visible.has(row.key));
        batchUpdates(() => {
          for (const row of queued.rows)
            if (!visible.has(row.key)) rows.delete(row.key);
        });
        if (batch.length === 0) return Effect.void;
        setRows(batch, () => 'reading');
        return read(batch, queued.context);
      });

    // The batches waiting for the drain fiber. A reset gives the next fiber a
    // fresh list, so a batch queued before it is never read after it.
    let pending: QueuedBatch[] = [];
    const drain = (from: QueuedBatch[]): Effect.Effect<void> =>
      Effect.suspend(() => {
        const next = from.shift();
        return next ? Effect.andThen(take(next), drain(from)) : Effect.void;
      });

    return {
      byKey,
      rows,
      /** Queues rows, in batches, under the trace that is current now. */
      enqueue: (missing: readonly DriveShareProvenanceRow[]) =>
        Effect.sync(() => {
          const context = telemetry.captureContext();
          for (let start = 0; start < missing.length; start += BATCH) {
            const batch = missing.slice(start, start + BATCH);
            setRows(batch, () => 'queued');
            pending.push({ rows: batch, context });
          }
          // A fiber already draining picks the new batches up after its read.
          runDrain(drain(pending), { onlyIfMissing: true });
        }),
      /** Drops every read, queued or in flight; labels stay unless cleared. */
      reset: (clearLabels: boolean) =>
        Effect.sync(() => {
          pending = [];
          // Starting a fiber on the empty list interrupts the one reading.
          runDrain(drain(pending));
          rows.clear();
          if (clearLabels) setByKey(new Map());
        }),
    };
  });

class ShareProvenanceReads extends Context.Service<
  ShareProvenanceReads,
  Effect.Success<ReturnType<typeof makeShareProvenanceReads>>
>()('drive/ShareProvenanceReads') {}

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
  services: Layer.Layer<DriveShareProvenanceReader | DriveTelemetry>;
  /** Also read folders' provenance; the redesign lists shared folders. */
  folders?: Accessor<boolean>;
}): DriveShareProvenanceSource {
  // Bumped to read every row on screen again.
  const [epoch, setEpoch] = createSignal(0);

  const wanted = createMemo<readonly DriveShareProvenanceRow[]>(() => {
    if (!options.enabled()) return [];
    const entries = new Map<string, DriveShareProvenanceRow>();
    for (const entity of options.entities()) {
      const type = provenanceType(entity.type, options.folders?.() ?? false);
      if (!type) continue;
      const key = driveShareProvenanceKey(type, entity.id);
      entries.set(key, { key, type, id: entity.id });
    }
    return [...entries.values()];
  });

  const runtime = createDriveRuntime(
    Layer.effect(
      ShareProvenanceReads,
      makeShareProvenanceReads(
        () => new Set(untrack(wanted).map((row) => row.key))
      )
    ).pipe(Layer.provide(options.services))
  );
  const reads = runtime.runSync(ShareProvenanceReads);
  const { rows, byKey } = reads;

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

  createEffect(() => {
    epoch();
    if (!options.enabled()) {
      runtime.runSync(reads.reset(true));
      return;
    }
    // Each row's read is checked untracked: a failed read waits for the rows
    // on screen to change instead of retrying at once.
    const shown = wanted();
    const missing = untrack(() => shown.filter((row) => !isAsked(row.key)));
    if (missing.length > 0) runtime.runSync(reads.enqueue(missing));
  });

  return {
    byKey,
    get: (entity) =>
      byKey().get(driveShareProvenanceKey(entity.type, entity.id)),
    isLoading,
    hasError: () => wanted().some((row) => rows.get(row.key) === 'failed'),
    refresh: () => {
      // Keep the labels on screen until their rows are read again.
      runtime.runSync(reads.reset(false));
      setEpoch((value) => value + 1);
    },
  };
}
