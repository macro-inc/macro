import { afterEach, expect, it, vi } from 'vitest';
import { createPipelineRecordPreviewBatcher } from './pipeline-record-previews';

const TRACKED = '0190a000-0000-7000-8000-000000000001';
const UNTRACKED = '0190a000-0000-7000-8000-000000000002';
const OTHER = '0190a000-0000-7000-8000-000000000003';

afterEach(() => vi.useRealTimers());

it('asks each pipeline once for the records its chips name', async () => {
  vi.useFakeTimers();
  const fetch = vi.fn(async (pipelineId: string, recordIds: string[]) =>
    pipelineId === 'deals'
      ? new Map([
          [
            TRACKED,
            { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
          ],
        ])
      : new Map(recordIds.map((id) => [id, { id, name: 'Pat Example' }]))
  );
  const load = createPipelineRecordPreviewBatcher(fetch);
  const results = Promise.all([
    load('deals', TRACKED),
    load('deals', UNTRACKED),
    load('deals', TRACKED.toUpperCase()),
    load('people', OTHER),
  ]);
  await vi.advanceTimersByTimeAsync(35);

  expect(fetch).toHaveBeenCalledTimes(2);
  expect(fetch).toHaveBeenCalledWith('deals', [
    TRACKED,
    UNTRACKED,
    TRACKED.toUpperCase(),
  ]);
  expect(fetch).toHaveBeenCalledWith('people', [OTHER]);
  expect(await results).toEqual([
    { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
    null,
    { id: TRACKED, name: 'Tracked Co', detail: 'tracked.example.com' },
    { id: OTHER, name: 'Pat Example' },
  ]);
});

it('fails only the records of a pipeline whose request failed', async () => {
  vi.useFakeTimers();
  const load = createPipelineRecordPreviewBatcher(async (pipelineId) => {
    if (pipelineId === 'unshared') throw new Error('unauthorized');
    return new Map([[TRACKED, { id: TRACKED, name: 'Tracked Co' }]]);
  });
  const failed = expect(load('unshared', TRACKED)).rejects.toThrow(
    'unauthorized'
  );
  const named = load('deals', TRACKED);
  await vi.advanceTimersByTimeAsync(35);
  await failed;
  expect(await named).toEqual({ id: TRACKED, name: 'Tracked Co' });
});
