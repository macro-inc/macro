import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDeferredQueryRereads } from './deferred-query-rereads';
import {
  onQueryReadersShown,
  queryReadersParked,
  queryReadersShown,
  registerQueryReader,
} from './parked-readers';

let visibility: DocumentVisibilityState;
function setVisibility(value: DocumentVisibilityState) {
  visibility = value;
  document.dispatchEvent(new Event('visibilitychange'));
}

beforeEach(() => {
  visibility = 'visible';
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(
    () => visibility
  );
});
afterEach(() => {
  vi.unstubAllGlobals();
  setVisibility('visible');
  vi.restoreAllMocks();
});

describe('deferred query rereads', () => {
  it('runs immediately without a listener when visible', () => {
    const listen = vi.spyOn(document, 'addEventListener');
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run);
    queue.request(1);
    queue.request(2, true);
    expect(run.mock.calls).toEqual([
      [1, false],
      [2, true],
    ]);
    expect(listen).not.toHaveBeenCalled();
  });

  it('coalesces hidden updates per operation and unregisters after catch-up', () => {
    setVisibility('hidden');
    const listen = vi.spyOn(document, 'addEventListener');
    const unlisten = vi.spyOn(document, 'removeEventListener');
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run);
    for (let i = 0; i < 20; i++) queue.request(1);
    queue.request(2, true);
    expect(run).not.toHaveBeenCalled();
    expect(listen).toHaveBeenCalledOnce();
    setVisibility('hidden');
    expect(run).not.toHaveBeenCalled();

    setVisibility('visible');
    expect(run.mock.calls).toEqual([
      [1, false],
      [2, true],
    ]);
    expect(unlisten).toHaveBeenCalledOnce();
    setVisibility('visible');
    expect(run).toHaveBeenCalledTimes(2);
  });

  it.each([
    [true, false],
    [false, true],
  ])('keeps ordinary invalidation across %s then %s', (first, second) => {
    setVisibility('hidden');
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run);
    queue.request(1, first);
    queue.request(1, second);
    setVisibility('visible');
    expect(run).toHaveBeenCalledExactlyOnceWith(1, false);
  });

  it('consumes pending work if a visible push arrives before visibilitychange', () => {
    setVisibility('hidden');
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run);
    queue.request(1);
    visibility = 'visible';
    queue.request(1, true);
    expect(run).toHaveBeenCalledExactlyOnceWith(1, false);
    setVisibility('visible');
    expect(run).toHaveBeenCalledOnce();
  });

  it('forgets unmounted operations and their registration intent', () => {
    setVisibility('hidden');
    const unlisten = vi.spyOn(document, 'removeEventListener');
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run);
    queue.request(1);
    queue.forget(1);
    expect(unlisten).toHaveBeenCalledOnce();
    setVisibility('visible');
    expect(run).not.toHaveBeenCalled();
    queue.request(1, true);
    expect(run).toHaveBeenCalledExactlyOnceWith(1, true);
  });

  it('leaves later operations pending if the page hides during catch-up', () => {
    setVisibility('hidden');
    const run = vi.fn((key: number) => {
      if (key === 1) setVisibility('hidden');
    });
    const queue = createDeferredQueryRereads(run);
    queue.request(1);
    queue.request(2);
    setVisibility('visible');
    expect(run).toHaveBeenCalledExactlyOnceWith(1, false);
    setVisibility('visible');
    expect(run).toHaveBeenLastCalledWith(2, false);
  });

  it('runs without browser visibility in non-page environments', () => {
    vi.stubGlobal('document', undefined);
    const run = vi.fn();
    createDeferredQueryRereads(run).request(1);
    expect(run).toHaveBeenCalledExactlyOnceWith(1, false);
  });

  it('defers a query whose readers are all parked, and rereads it once when one shows', async () => {
    let parkedLive = false;
    let otherLive = false;
    const releaseParked = registerQueryReader(7, () => parkedLive);
    const releaseOther = registerQueryReader(7, () => otherLive);
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run, {
      parked: queryReadersParked,
      onShown: onQueryReadersShown,
    });
    try {
      queue.request(7);
      queue.request(7);
      queue.request(8);
      // No reader registered for 8: it reads as before.
      expect(run.mock.calls).toEqual([[8, false]]);

      parkedLive = true;
      queryReadersShown();
      await Promise.resolve();
      expect(run.mock.calls).toEqual([
        [8, false],
        [7, false],
      ]);
    } finally {
      releaseParked();
      releaseOther();
    }
  });

  it('rereads at once while any reader of the query is live', () => {
    const releaseParked = registerQueryReader(9, () => false);
    const releaseLive = registerQueryReader(9, () => true);
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run, {
      parked: queryReadersParked,
      onShown: onQueryReadersShown,
    });
    try {
      queue.request(9);
      expect(run).toHaveBeenCalledWith(9, false);
    } finally {
      releaseParked();
      releaseLive();
    }
  });

  it('re-defers a query still parked when another reader shows, without looping', async () => {
    const releaseStillParked = registerQueryReader(11, () => false);
    let shownLive = false;
    const releaseShown = registerQueryReader(12, () => shownLive);
    const run = vi.fn();
    const queue = createDeferredQueryRereads(run, {
      parked: queryReadersParked,
      onShown: onQueryReadersShown,
    });
    try {
      queue.request(11);
      queue.request(12);
      shownLive = true;
      queryReadersShown();
      await Promise.resolve();
      expect(run.mock.calls).toEqual([[12, false]]);
    } finally {
      releaseStillParked();
      releaseShown();
    }
  });

  it('keeps a query live while another reader sharing its live function stays', () => {
    const shared = () => true;
    const releaseFirst = registerQueryReader(13, shared);
    const releaseSecond = registerQueryReader(13, shared);
    const releaseParked = registerQueryReader(13, () => false);
    try {
      releaseFirst();
      expect(queryReadersParked(13)).toBe(false);
    } finally {
      releaseSecond();
      releaseParked();
    }
  });
});
