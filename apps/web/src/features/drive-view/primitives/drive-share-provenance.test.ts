import * as Effect from 'effect/Effect';
import * as Layer from 'effect/Layer';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import {
  type DriveShareProvenanceAnswer,
  DriveShareProvenanceReader,
  type DriveShareProvenanceRow,
} from '../context/drive-services';
import { DriveReadError } from '../core/drive-errors';
import { createDriveShareProvenanceSource } from './drive-share-provenance';
import { recordingTelemetry } from './drive-telemetry.test-helpers';

type Request = {
  ids: string[];
  answer: (answer: DriveShareProvenanceAnswer) => void;
  fail: () => void;
  breaks: () => void;
};

const databases = (count: number, from = 0) =>
  Array.from({ length: count }, (_, index) => ({
    type: 'database' as const,
    id: `db-${from + index}`,
  }));

/** The answer for `ids`, with a team edge on the `shared` ones. */
const page = (
  ids: string[],
  shared: string[],
  whole = true
): DriveShareProvenanceAnswer => ({
  found: ids
    .filter((id) => shared.includes(id))
    .map((id) => ({
      entityType: 'database',
      entityId: id,
      kind: 'team' as const,
      teamId: 't',
      teamName: 'Acme',
    })),
  whole,
  returned: ids.length,
});

/**
 * The provenance source on an in-memory reader: each read waits until the
 * test answers or fails it, and a read Drive gave up on is marked cancelled.
 */
function setup(initial: ReturnType<typeof databases>) {
  const requests: Request[] = [];
  const cancelled: string[][] = [];
  const reader = Layer.succeed(DriveShareProvenanceReader, {
    read: (rows: readonly DriveShareProvenanceRow[]) =>
      Effect.callback<DriveShareProvenanceAnswer, DriveReadError>((resume) => {
        const ids = rows.map((row) => row.id);
        requests.push({
          ids,
          answer: (answer) => resume(Effect.succeed(answer)),
          fail: () =>
            resume(
              Effect.fail(new DriveReadError({ read: 'share_provenance' }))
            ),
          breaks: () => resume(Effect.die(new Error('malformed answer'))),
        });
        return Effect.sync(() => cancelled.push(ids));
      }),
  });
  const telemetry = recordingTelemetry();
  return createRoot((dispose) => {
    const [enabled, setEnabled] = createSignal(true);
    const [entities, setEntities] = createSignal(initial);
    const source = createDriveShareProvenanceSource({
      enabled,
      entities,
      services: Layer.mergeAll(reader, telemetry.layer),
    });
    return {
      source,
      requests,
      cancelled,
      readErrors: () => telemetry.spans.flatMap((span) => span.errors),
      spans: () =>
        telemetry.spans.map((span) => ({
          name: span.name,
          trace: span.parent,
        })),
      setEnabled,
      setEntities,
      setTrace: telemetry.moveTo,
      dispose,
    };
  });
}

describe('createDriveShareProvenanceSource', () => {
  it('reads one batch at a time and stops reading when the tab is left', () => {
    const view = setup(databases(450));
    expect(view.requests).toHaveLength(1);
    expect(view.requests[0].ids).toHaveLength(200);

    view.requests[0].answer(page(view.requests[0].ids, ['db-1']));
    expect(view.requests).toHaveLength(2);
    expect(view.source.get({ type: 'database', id: 'db-1' })?.teamName).toBe(
      'Acme'
    );

    view.setEnabled(false);
    expect(view.cancelled).toEqual([view.requests[1].ids]);
    view.requests[1].answer(page(view.requests[1].ids, ['db-201']));
    expect(view.requests).toHaveLength(2);
    expect(view.source.isLoading()).toBe(false);
    expect(view.source.byKey().size).toBe(0);
    view.dispose();
  });

  it('reads again a row an errored answer left without an edge', () => {
    const view = setup(databases(2));
    view.requests[0].answer(page(['db-0', 'db-1'], ['db-0'], false));

    view.setEntities(databases(3));
    expect(view.requests[1].ids.sort()).toEqual(['db-1', 'db-2']);
    view.dispose();
  });

  it('reports a failed read until the list is refreshed, and keeps reading the queue', () => {
    const view = setup(databases(250));
    view.requests[0].fail();
    expect(view.source.hasError()).toBe(true);
    expect(view.requests).toHaveLength(2);
    view.requests[1].answer(page(view.requests[1].ids, []));
    expect(view.source.isLoading()).toBe(false);

    view.source.refresh();
    expect(view.source.hasError()).toBe(false);
    view.requests[2].answer(page(view.requests[2].ids, []));
    view.requests[3].answer(page(view.requests[3].ids, []));
    expect(view.source.hasError()).toBe(false);
    view.dispose();
  });

  it('fails a batch whose answer breaks, and keeps reading the queue', () => {
    const view = setup(databases(250));
    view.requests[0].breaks();
    expect(view.source.hasError()).toBe(true);
    expect(view.readErrors()).toHaveLength(1);

    expect(view.requests).toHaveLength(2);
    view.requests[1].answer(page(view.requests[1].ids, ['db-201']));
    expect(view.source.get({ type: 'database', id: 'db-201' })?.teamName).toBe(
      'Acme'
    );
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('reports an error only while a failed row is on screen', () => {
    const view = setup(databases(2));
    // An errored answer settles only db-0, which carries an edge.
    view.requests[0].answer(page(['db-0'], ['db-0'], false));
    expect(view.source.hasError()).toBe(true);

    // The failed row, db-1, leaves the list.
    view.setEntities(databases(1));
    expect(view.source.hasError()).toBe(false);

    // It comes back and is read again, this time whole.
    view.setEntities(databases(2));
    expect(view.source.isLoading()).toBe(true);
    expect(view.requests[1].ids).toEqual(['db-1']);
    view.requests[1].answer(page(['db-1'], []));
    expect(view.source.hasError()).toBe(false);
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('reads every row again on refresh, and drops the answer asked for before it', () => {
    const view = setup(databases(2));
    view.source.refresh();

    expect(view.cancelled).toEqual([['db-0', 'db-1']]);
    view.requests[0].answer(page(['db-0', 'db-1'], ['db-0']));
    expect(view.source.byKey().size).toBe(0);
    expect(view.requests[1].ids.sort()).toEqual(['db-0', 'db-1']);
    view.dispose();
  });

  it('stops its read when Drive closes', () => {
    const view = setup(databases(2));
    view.dispose();
    expect(view.cancelled).toEqual([['db-0', 'db-1']]);
  });
});

describe('createDriveShareProvenanceSource, as the list changes', () => {
  it('skips queued rows the list stopped showing', () => {
    const view = setup(databases(400));
    view.setEntities(databases(3));
    view.requests[0].answer(page(view.requests[0].ids, []));
    expect(view.requests).toHaveLength(1);
    expect(view.source.isLoading()).toBe(false);
    view.dispose();
  });

  it('clears a label a whole answer no longer carries', () => {
    const view = setup(databases(1));
    view.requests[0].answer(page(['db-0'], ['db-0']));
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeDefined();

    view.source.refresh();
    // The label stays on screen until its row is read again.
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeDefined();
    view.requests[1].answer(page(['db-0'], []));
    expect(view.source.get({ type: 'database', id: 'db-0' })).toBeUndefined();
    view.dispose();
  });
});

describe('createDriveShareProvenanceSource, traces', () => {
  it('reads each batch under the trace that queued it', () => {
    const view = setup(databases(1));
    view.setTrace('second');
    view.setEntities(databases(2));
    // The batch runs later, under whatever trace is current then.
    view.setTrace('third');
    view.requests[0].answer(page(['db-0'], []));

    expect(view.requests[1].ids).toEqual(['db-1']);
    expect(view.spans()).toEqual([
      { name: 'drive.share_provenance', trace: 'first' },
      { name: 'drive.share_provenance', trace: 'second' },
    ]);
    view.dispose();
  });
});
