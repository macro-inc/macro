import { routineSuggestionKeys } from '@app/features/routine-suggestions/queries/keys';
import {
  publishDraftDeleted,
  publishDraftLifecycleChange,
  publishDraftRestoration,
  publishDraftSent,
} from '@queries/email/draft-lifecycle-events';
import type { Suggestion as WireSuggestion } from '@service-scheduled-action/generated/schemas';
import { renderHook, waitFor } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  QueryObserver,
} from '@tanstack/solid-query';
import { err, ok, ResultAsync } from 'neverthrow';
import type { ParentProps } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import type { Suggestion } from '../core/suggestion';
import { toSuggestion } from './decode';
import { useSuggestionsSource } from './suggestions-source';

const DONE: WireSuggestion = {
  id: 'suggestion-1',
  title: 'Review the vendor contract',
  summary: 'Renewal terms changed.',
  importance: 80,
  dedupKey: 'vendor-contract',
  categories: [],
  state: 'accepted',
  status: 'done',
  isNew: false,
  createdAt: '2026-11-09T06:00:00Z',
  stateChangedAt: '2026-11-09T08:00:00Z',
  updatedAt: '2026-11-09T08:00:00Z',
  about: [{ entityType: 'document', entityId: 'document-1', partId: null }],
  produced: [],
  kind: 'entity',
  action: 'review',
};
const COUNTS = { open: 0, running: 0, failed: 0, done: 1 };
/** An open reply suggestion with the draft a session wrote for it. */
const DRAFTED: WireSuggestion = {
  ...DONE,
  id: 'reply-1',
  title: 'Answer about the renewal',
  state: 'proposed',
  status: 'open',
  stateChangedAt: '2026-11-09T06:00:00Z',
  about: [{ entityType: 'email_thread', entityId: 'thread-1', partId: null }],
  action: 'reply',
  draft: {
    entityType: 'email_thread',
    entityId: 'thread-1',
    partId: 'draft-1',
    unsent: true,
  },
};
/** The same suggestion once its draft is deleted or sent. */
const UNDRAFTED: WireSuggestion = {
  ...DRAFTED,
  draft: { ...DRAFTED.draft!, unsent: false },
};

const server = vi.hoisted(() => ({
  feedFails: false,
  /** The open list; the done list is `listed`. */
  open: [] as WireSuggestion[],
  listed: undefined as WireSuggestion[] | undefined,
  /** How many feed reads were made. */
  reads: 0,
  /** The next feed reads, in turn, wait on these before they answer. */
  gates: [] as Promise<void>[],
  /** The dismissal call fails (its answer lost, or refused). */
  dismissFails: false,
  /** What an accept answers: the suggestion as it is now. */
  acceptChanged: undefined as WireSuggestion | undefined,
  /** Runs as the server answers a restore. */
  onRestore: undefined as (() => void) | undefined,
}));

vi.mock('@service-scheduled-action/client', () => ({
  scheduledActionClient: {
    suggestionGeneration: async () => ok({ state: 'idle' }),
    listSuggestions: async () => {
      server.reads++;
      const failing = server.feedFails;
      const open = server.open;
      const listed = server.listed;
      await server.gates.shift();
      return failing
        ? err([{ code: 'HTTP_ERROR', message: 'unavailable' }])
        : ok({
            suggestions: open,
            done: listed ?? [DONE],
            counts: COUNTS,
          });
    },
    restoreSuggestion: async () => {
      server.onRestore?.();
      return ok(undefined);
    },
    acceptSuggestion: async () => ok({ changed: server.acceptChanged ?? null }),
    dismissSuggestion: async () =>
      server.dismissFails
        ? err([{ code: 'HTTP_ERROR', message: 'connection lost' }])
        : ok(undefined),
  },
}));
vi.mock('../use-suggestions-flag', () => ({
  useSuggestionsFlag: () => () => true,
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user-1' }));

function mount(
  client = new QueryClient({
    defaultOptions: {
      queries: { refetchOnWindowFocus: false, retry: false },
    },
  })
) {
  const wrapper = (props: ParentProps) => (
    <QueryClientProvider client={client}>{props.children}</QueryClientProvider>
  );
  const { result, cleanup } = renderHook(() => useSuggestionsSource(), {
    wrapper,
  });

  return { client, source: result, unmount: cleanup };
}

/** The draft the reply's card offers, if any. */
function offeredDraft(source: ReturnType<typeof mount>['source']) {
  const reply = source.feed()?.suggestions.find((row) => row.id === 'reply-1');
  return reply?.kind === 'entity' ? reply.draft?.partId : undefined;
}

/** A wire suggestion as the row held it. */
function decoded(wire: WireSuggestion): Suggestion {
  const suggestion = toSuggestion(wire);
  if (!suggestion) throw new Error('undecodable fixture');
  return suggestion;
}

beforeEach(() => {
  server.feedFails = false;
  server.open = [];
  server.listed = undefined;
  server.reads = 0;
  server.gates = [];
  server.dismissFails = false;
  server.acceptChanged = undefined;
  server.onRestore = undefined;
});

it('shows a restored suggestion open even when the read after the restore fails', async () => {
  const { source } = mount();
  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('done')
  );

  server.feedFails = true;
  await source.restore(decoded(DONE));

  expect(source.feed()?.suggestions[0]?.status).toBe('open');
});

it('puts a restored dismissal back in the feed, open, when the read after it fails', async () => {
  server.listed = [];
  const { source } = mount();
  await waitFor(() => expect(source.feed()?.suggestions).toEqual([]));

  server.feedFails = true;
  await source.restore(decoded({ ...DONE, state: 'dismissed' }));

  expect(source.feed()?.suggestions).toMatchObject([
    { id: 'suggestion-1', status: 'open' },
  ]);
});

it('shows a restored suggestion open before the read after the restore answers', async () => {
  const { source } = mount();
  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('done')
  );

  server.gates.push(new Promise<void>(() => {}));
  await source.restore(decoded(DONE));

  expect(source.feed()?.suggestions[0]?.status).toBe('open');
});

it('keeps a restored suggestion open over a read that answered just before the restore', async () => {
  const { source } = mount();
  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('done')
  );
  // A read goes out before the restore, and answers (still done) as the
  // server takes the restore; the read after it fails.
  let release: () => void = () => {};
  server.gates.push(
    new Promise<void>((resolve) => {
      release = resolve;
    })
  );
  const before = source.refresh();
  server.onRestore = () => {
    release();
    server.feedFails = true;
  };

  await source.restore(decoded(DONE));
  await before;

  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('open')
  );
});

it('holds a write until the read that replaced its own answers', async () => {
  const { source } = mount();
  await waitFor(() => expect(source.feed()).toBeDefined());
  // The write's read never answers: Undo's read replaces it, and answers
  // when released.
  server.gates.push(new Promise<void>(() => {}));
  let release: () => void = () => {};
  server.gates.push(
    new Promise<void>((resolve) => {
      release = resolve;
    })
  );
  let settled = false;
  const waiting = (async () => {
    await source.refresh();
    settled = true;
  })();
  await waitFor(() => expect(server.gates).toHaveLength(1));

  await source.restore(decoded(DONE));
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(settled).toBe(false);

  release();
  await waiting;
  expect(settled).toBe(true);
});

it('holds a write through two reads that replaced its own', async () => {
  const { source } = mount();
  await waitFor(() => expect(source.feed()).toBeDefined());
  // The write's read and Undo's never answer; a third write's read
  // replaces Undo's and answers when released.
  server.gates.push(new Promise<void>(() => {}));
  server.gates.push(new Promise<void>(() => {}));
  let release: () => void = () => {};
  server.gates.push(
    new Promise<void>((resolve) => {
      release = resolve;
    })
  );
  let settled = false;
  const waiting = (async () => {
    await source.refresh();
    settled = true;
  })();
  await waitFor(() => expect(server.gates).toHaveLength(2));
  await source.restore(decoded(DONE));
  await waitFor(() => expect(server.gates).toHaveLength(1));
  const third = source.refresh();
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(settled).toBe(false);

  release();
  await Promise.all([waiting, third]);
  expect(settled).toBe(true);
});

it('leaves a restored suggestion as a later write left it when the read after the restore fails', async () => {
  const { source } = mount();
  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('done')
  );
  let release: () => void = () => {};
  server.gates.push(
    new Promise<void>((resolve) => {
      release = resolve;
    })
  );
  server.feedFails = true;
  await source.restore(decoded(DONE));
  // Taken up again before the read after the restore answers; the server
  // answers with it done.
  server.acceptChanged = { ...DONE, updatedAt: '2026-11-09T09:00:00Z' };
  await source.accept(decoded({ ...DONE, status: 'open' }));
  await waitFor(() =>
    expect(source.feed()?.suggestions[0]?.status).toBe('done')
  );

  release();
  await new Promise((resolve) => setTimeout(resolve, 30));

  expect(source.feed()?.suggestions[0]?.status).toBe('done');
});

it('reads routine ideas again after a dismissal, without holding the dismissal for it', async () => {
  const { client, source } = mount();
  await waitFor(() => expect(source.feed()).toBeDefined());
  // The sidebar reads the ideas: the first answer comes at once, the one
  // after the dismissal never does.
  const read = vi
    .fn<() => Promise<string[]>>()
    .mockResolvedValueOnce(['idea'])
    .mockReturnValue(new Promise<string[]>(() => {}));
  const ideas = new QueryObserver(client, {
    queryKey: routineSuggestionKeys.all.queryKey,
    queryFn: read,
  });
  const stop = ideas.subscribe(() => {});
  await waitFor(() => expect(ideas.getCurrentResult().data).toEqual(['idea']));

  await source.dismiss('suggestion-1');

  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  expect(ideas.getCurrentResult().fetchStatus).toBe('fetching');
  stop();
});

it('reads routine ideas again when a dismissal fails, which may have taken one', async () => {
  const { client, source } = mount();
  await waitFor(() => expect(source.feed()).toBeDefined());
  const read = vi.fn<() => Promise<string[]>>().mockResolvedValue(['idea']);
  const ideas = new QueryObserver(client, {
    queryKey: routineSuggestionKeys.all.queryKey,
    queryFn: read,
  });
  const stop = ideas.subscribe(() => {});
  await waitFor(() => expect(ideas.getCurrentResult().data).toEqual(['idea']));
  server.dismissFails = true;

  const sent = await ResultAsync.fromPromise(
    source.dismiss('suggestion-1'),
    (error) => error
  );

  expect(sent.isErr()).toBe(true);
  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  stop();
});

it('drops a read of the routine ideas that was out before the dismissal', async () => {
  const { client, source } = mount();
  await waitFor(() => expect(source.feed()).toBeDefined());
  let answer: (ideas: string[]) => void = () => {};
  // Cancelled by the dismissal, so it settles as an error.
  const before = ResultAsync.fromPromise(
    client.fetchQuery({
      queryKey: routineSuggestionKeys.all.queryKey,
      queryFn: () =>
        new Promise<string[]>((resolve) => {
          answer = resolve;
        }),
    }),
    (error) => error
  );

  await source.dismiss('suggestion-1');
  // The read answers with the ideas as they were before the dismissal.
  answer(['dismissed idea']);
  await before;

  await waitFor(() =>
    expect(
      client.getQueryState(routineSuggestionKeys.all.queryKey)?.isInvalidated
    ).toBe(true)
  );
  expect(client.getQueryData(routineSuggestionKeys.all.queryKey)).not.toEqual([
    'dismissed idea',
  ]);
});

it('drops a draft deleted in Mail from its card at once, then reads the feed', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  const reads = server.reads;
  // The read after the delete doesn't answer: the card already shows it.
  server.gates.push(new Promise<void>(() => {}));

  publishDraftDeleted('draft-1', 'inbox-1');

  await waitFor(() => expect(offeredDraft(source)).toBeUndefined());
  expect(server.reads).toBe(reads + 1);
});

it('drops a queued delete’s draft without reading the feed, which would still find it', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  const reads = server.reads;
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    publishDraftDeleted('draft-1', 'inbox-1', { queued: true });

    await vi.waitFor(() => expect(offeredDraft(source)).toBeUndefined());
    await vi.advanceTimersByTimeAsync(1_000);
    expect(server.reads).toBe(reads);
  } finally {
    vi.useRealTimers();
  }
});

it('leaves the feed alone for a draft no card links, and for a scheduled one', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  const reads = server.reads;
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    publishDraftDeleted('another-draft');
    publishDraftSent('another-draft');
    // Scheduled or unscheduled: still a draft, as the server says.
    publishDraftLifecycleChange('draft-1', 'inbox-1');

    await vi.advanceTimersByTimeAsync(1_000);
    expect(offeredDraft(source)).toBe('draft-1');
    expect(server.reads).toBe(reads);
  } finally {
    vi.useRealTimers();
  }
});

it('reads the feed when an Undo of a send restores a draft a card links', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  const reads = server.reads;

  publishDraftRestoration({
    draftId: 'draft-2',
    restoration: { originalDraftId: 'draft-1', threadId: 'thread-1' },
  });

  await waitFor(() => expect(server.reads).toBe(reads + 1));
});

it('reads a sent reply’s card once more a moment later, while the server hasn’t closed it', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    const reads = server.reads;
    server.open = [UNDRAFTED];

    publishDraftSent('draft-1', 'inbox-1');

    await vi.waitFor(() => expect(offeredDraft(source)).toBeUndefined());
    expect(server.reads).toBe(reads + 1);
    server.open = [];
    server.listed = [{ ...UNDRAFTED, state: 'accepted', status: 'done' }];
    await vi.advanceTimersByTimeAsync(10_000);
    await vi.waitFor(() =>
      expect(source.feed()?.suggestions[0]?.status).toBe('done')
    );
    expect(server.reads).toBe(reads + 2);
  } finally {
    vi.useRealTimers();
  }
});

it('reads a sent reply’s card once when the server closed it already', async () => {
  server.open = [DRAFTED];
  const { source } = mount();
  await waitFor(() => expect(offeredDraft(source)).toBe('draft-1'));
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  try {
    const reads = server.reads;
    server.open = [];
    server.listed = [{ ...UNDRAFTED, state: 'accepted', status: 'done' }];

    publishDraftSent('draft-1');

    await vi.waitFor(() =>
      expect(source.feed()?.suggestions[0]?.status).toBe('done')
    );
    await vi.advanceTimersByTimeAsync(10_000);
    expect(server.reads).toBe(reads + 1);
  } finally {
    vi.useRealTimers();
  }
});

it('reads the feed each time For you opens, even when the copy it holds is fresh', async () => {
  const client = new QueryClient({
    defaultOptions: {
      queries: {
        refetchOnWindowFocus: false,
        retry: false,
        staleTime: 5 * 60_000,
      },
    },
  });
  const first = mount(client);
  await waitFor(() => expect(first.source.feed()).toBeDefined());
  first.unmount();
  const reads = server.reads;

  const again = mount(client);

  await waitFor(() => expect(server.reads).toBe(reads + 1));
  expect(again.source.feed()).toBeDefined();
});
