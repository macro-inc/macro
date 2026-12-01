import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

type Origin = { draft_id: string; trigger: 'click' | 'ahead'; opened: boolean };

const fake = vi.hoisted(() => ({
  refetch: vi.fn(async () => {}),
  mutate: vi.fn(),
  origins: undefined as unknown,
}));

vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true, loading: false }),
}));
vi.mock('@core/util/connectivity', () => ({
  createBrowserOfflineSignal: () => () => false,
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { alert: vi.fn(), failure: vi.fn() },
}));
vi.mock('../suggestions/components/draft-origin-bar', () => ({
  DraftOriginBar: () => null,
}));
vi.mock('../suggestions/draft-origin', () => ({
  rewriteDraftReply: vi.fn(),
}));
vi.mock('@queries/email/draft-reply', () => ({
  draftReplyHitUsageLimit: () => false,
  useDraftReplyOriginsQuery: () => fake.origins,
  useDraftReplyMutation: () => ({ mutate: fake.mutate }),
  useDraftReplyWriting: () => () => false,
  useMarkDraftReplyOpenedMutation: () => ({ mutate: vi.fn() }),
}));

const { createDraftReplyAdapter } = await import('./draft-reply-adapter');

const [origins, setOrigins] = createStore({
  isPending: false,
  isSuccess: true,
  isError: false,
  isFetching: false,
  dataUpdatedAt: 0,
  data: [] as Origin[],
  refetch: fake.refetch,
});
fake.origins = origins;

function adapter() {
  return createRoot(() =>
    createDraftReplyAdapter({
      threadId: () => 'thread-1',
      owned: () => true,
      refresh: async () => {},
    })
  ).capability;
}

describe('a draft opening by itself on phones', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-01T12:00:00Z'));
    fake.refetch.mockClear();
    setOrigins({
      isPending: false,
      isSuccess: true,
      isError: false,
      isFetching: false,
      dataUpdatedAt: Date.now() - 60_000,
      data: [],
    });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('waits for origins read after a draft written ahead of time arrived, then keeps it closed', () => {
    const draftReply = adapter();

    expect(draftReply.opensItself('draft-ahead')).toBeUndefined();
    expect(fake.refetch).toHaveBeenCalledOnce();

    vi.advanceTimersByTime(200);
    setOrigins({
      dataUpdatedAt: Date.now(),
      data: [{ draft_id: 'draft-ahead', trigger: 'ahead', opened: false }],
    });
    expect(draftReply.opensItself('draft-ahead')).toBe(false);
  });

  it('opens the person’s own draft once origins read after it confirm Macro did not write it', () => {
    const draftReply = adapter();

    expect(draftReply.opensItself('draft-own')).toBeUndefined();
    setOrigins({ isFetching: true });
    expect(draftReply.opensItself('draft-own')).toBeUndefined();

    vi.advanceTimersByTime(200);
    setOrigins({ isFetching: false, dataUpdatedAt: Date.now() });
    expect(draftReply.opensItself('draft-own')).toBe(true);
    expect(fake.refetch).toHaveBeenCalledOnce();
  });

  it('decides without another read when origins arrive after the draft was seen', () => {
    setOrigins({ isPending: true, isSuccess: false });
    const draftReply = adapter();

    expect(draftReply.opensItself('draft-own')).toBeUndefined();
    vi.advanceTimersByTime(200);
    setOrigins({
      isPending: false,
      isSuccess: true,
      dataUpdatedAt: Date.now(),
    });

    expect(draftReply.opensItself('draft-own')).toBe(true);
    expect(fake.refetch).not.toHaveBeenCalled();
  });
});

describe('Draft reply from a failure toast’s Try again', () => {
  it('sends nothing once the thread is no longer the person’s own', () => {
    fake.mutate.mockClear();
    let owned = true;
    const draftReply = createRoot(
      () =>
        createDraftReplyAdapter({
          threadId: () => 'thread-1',
          owned: () => owned,
          refresh: async () => {},
        }).capability
    );

    owned = false;
    draftReply.draft();
    expect(fake.mutate).not.toHaveBeenCalled();

    owned = true;
    draftReply.draft();
    expect(fake.mutate).toHaveBeenCalledOnce();
  });
});
