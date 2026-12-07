import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { PreviewItem } from '@queries/preview/types';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SuggestionTarget } from './core/suggestion';
import {
  composerDraft,
  createSuggestionActions,
  openSuggestion,
  type ReadPreview,
} from './suggestion-actions';

const preview = vi.hoisted(() => ({
  item: {} as Record<string, unknown>,
}));

vi.mock('@queries/preview/preview', () => ({
  getItemPreview: async () => preview.item,
}));
vi.mock('@app/features/agents-view/primitives/open-page', () => ({
  openAgentsPage: vi.fn(),
}));
vi.mock('@app/features/calendar-view/calendar-navigation', () => ({
  openCalendarView: vi.fn(),
}));
vi.mock('@app/features/chat/ChatWithAgentButton', () => ({
  openChatWithInput: vi.fn(),
}));
vi.mock('@app/features/projects/project-content', () => ({
  projectHostedContent: vi.fn(),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: vi.fn(() => false),
}));

function host() {
  const openWithSplit = vi.fn();
  const actions = createSuggestionActions(
    { openWithSplit },
    {
      reviewRoutine: vi.fn(),
      turnOnRoutine: vi.fn(async () => {}),
    }
  );

  return { actions, openWithSplit };
}

describe('opening a suggestion’s document', () => {
  beforeEach(() => {
    preview.item = {};
  });

  it('opens the view for the document’s file type', async () => {
    preview.item = {
      id: 'document-1',
      type: 'document',
      access: 'access',
      loading: false,
      fileType: 'pdf',
    };
    const { actions, openWithSplit } = host();

    actions.openItem({ entityType: 'document', entityId: 'document-1' });

    await vi.waitFor(() =>
      expect(openWithSplit).toHaveBeenCalledWith(
        { type: 'pdf', id: 'document-1' },
        { activate: true, preferNewSplit: true }
      )
    );
  });

  it('opens a document it can’t read as a note, which says so, instead of nothing', async () => {
    preview.item = {
      id: 'document-1',
      type: 'document',
      access: 'no_access',
      loading: false,
    };
    const { actions, openWithSplit } = host();

    actions.openItem({ entityType: 'document', entityId: 'document-1' });

    await vi.waitFor(() =>
      expect(openWithSplit).toHaveBeenCalledWith(
        { type: 'md', id: 'document-1' },
        { activate: true, preferNewSplit: true }
      )
    );
  });
});

describe('opening a drafted reply’s suggestion', () => {
  const forYou = { type: 'component', id: 'for-you' };
  const threadSplit = { id: 'thread-split' } as SplitHandle;
  const forYouSplit = { id: 'for-you-split' } as SplitHandle;
  // The For you split, unless it is the split left out.
  const showingForYou = (exclude?: string) =>
    exclude === forYouSplit.id ? undefined : forYouSplit;
  const newSplit = (search: object) => ({
    activate: true,
    preferNewSplit: true,
    focusShownPane: false,
    search: { forYou: search },
  });

  beforeEach(() => {
    vi.mocked(isTouchDevice).mockReturnValue(false);
  });

  it('shows an open suggestion first on Today, in a new split', () => {
    const openWithSplit = vi.fn();

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'open' },
      { paneShowing: () => undefined, activeSplit: () => threadSplit },
      threadSplit
    );

    expect(openWithSplit).toHaveBeenCalledWith(
      forYou,
      newSplit({ suggestion: ['suggestion-1'] })
    );
  });

  it('shows a done suggestion first on Done, the only list that has it', () => {
    const openWithSplit = vi.fn();

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'done' },
      { paneShowing: () => undefined, activeSplit: () => threadSplit },
      threadSplit
    );

    expect(openWithSplit).toHaveBeenCalledWith(
      forYou,
      newSplit({ view: ['done'], suggestion: ['suggestion-1'] })
    );
  });

  it('brings up a For you another split shows, which takes the keyboard', () => {
    const openWithSplit = vi.fn();
    const paneShowing = vi.fn((_content: unknown, exclude?: string) =>
      showingForYou(exclude)
    );

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'open' },
      { paneShowing, activeSplit: () => forYouSplit },
      threadSplit
    );

    // The thread's split is the one left out, not the active one.
    expect(paneShowing).toHaveBeenCalledWith(forYou, 'thread-split');
    expect(openWithSplit).toHaveBeenCalledWith(forYou, {
      activate: true,
      preferNewSplit: false,
      focusShownPane: true,
      search: { forYou: { suggestion: ['suggestion-1'] } },
    });
  });

  it('leaves out the active split when the open has no split of its own', () => {
    const openWithSplit = vi.fn();
    const paneShowing = vi.fn((_content: unknown, exclude?: string) =>
      showingForYou(exclude)
    );

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'open' },
      { paneShowing, activeSplit: () => threadSplit }
    );

    expect(paneShowing).toHaveBeenCalledWith(forYou, 'thread-split');
    expect(openWithSplit).toHaveBeenCalledWith(
      forYou,
      expect.objectContaining({ preferNewSplit: false, focusShownPane: true })
    );
  });

  it('opens as before from For you’s own split, which doesn’t count as showing it', () => {
    const openWithSplit = vi.fn();

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'open' },
      {
        paneShowing: (_content, exclude) => showingForYou(exclude),
        activeSplit: () => forYouSplit,
      },
      forYouSplit
    );

    expect(openWithSplit).toHaveBeenCalledWith(
      forYou,
      newSplit({ suggestion: ['suggestion-1'] })
    );
  });

  it('opens as before on touch, where stacked panes keep pushing For you', () => {
    vi.mocked(isTouchDevice).mockReturnValue(true);
    const openWithSplit = vi.fn();

    openSuggestion(
      { openWithSplit },
      { id: 'suggestion-1', status: 'open' },
      {
        paneShowing: (_content, exclude) => showingForYou(exclude),
        activeSplit: () => threadSplit,
      },
      threadSplit
    );

    expect(openWithSplit).toHaveBeenCalledWith(
      forYou,
      newSplit({ suggestion: ['suggestion-1'] })
    );
  });
});

describe('a prompt’s composer draft', () => {
  const CHANNEL: PreviewItem = {
    id: 'channel-1',
    type: 'channel',
    access: 'access',
    loading: false,
    rawName: 'support',
    name: 'support',
    channelType: 'public',
  };
  const DOCUMENT: PreviewItem = {
    id: 'document-1',
    type: 'document',
    access: 'access',
    loading: false,
    rawName: 'Launch plan',
    name: 'Launch plan',
    fileType: 'pdf',
  };
  const ITEMS: SuggestionTarget[] = [
    { entityType: 'channel', entityId: 'channel-1', partId: 'message-1' },
    { entityType: 'email_thread', entityId: 'thread-1', partId: 'email-9' },
    { entityType: 'document', entityId: 'document-1' },
    { entityType: 'agent_session', entityId: 'session-1' },
  ];

  /** Reads `previews` by id; an item missing from it is one the viewer can't read. */
  function reader(previews: PreviewItem[]): ReadPreview {
    return async (item) =>
      previews.find((preview) => preview.id === item.id) ?? {
        id: item.id,
        type: item.type ?? 'document',
        access: 'no_access',
        loading: false,
      };
  }

  /** The chips the composer would show, as the agent receives them. */
  function chips(draft: string) {
    return [
      ...draft.matchAll(/<m-document-mention>(.*?)<\/m-document-mention>/g),
    ].map(([, json]) => JSON.parse(json ?? ''));
  }

  it('types the prompt after the items it is about, attached as chat attaches them', async () => {
    const draft = await composerDraft(
      'Read the attached message and plan.',
      ITEMS,
      reader([CHANNEL, DOCUMENT])
    );

    expect(draft.endsWith('\n\nRead the attached message and plan.')).toBe(
      true
    );
    expect(chips(draft)).toEqual([
      expect.objectContaining({
        documentId: 'channel-1',
        documentName: 'support',
        blockName: 'channel',
        blockParams: { channel_message_id: 'message-1' },
      }),
      // One the viewer can't read yet keeps an empty name for the chip to fill.
      expect.objectContaining({
        documentId: 'thread-1',
        documentName: '',
        blockName: 'email',
        blockParams: { email_message_id: 'email-9' },
      }),
      expect.objectContaining({
        documentId: 'document-1',
        documentName: 'Launch plan',
        blockName: 'pdf',
      }),
    ]);
  });

  it('attaches by id an item whose preview fails or takes too long', async () => {
    vi.useFakeTimers();
    try {
      // The channel never answers, the thread fails, the document throws
      // before it returns a promise.
      const read: ReadPreview = (item) => {
        if (item.id === 'document-1') throw new Error('unavailable');
        if (item.id === 'thread-1') {
          return Promise.reject(new Error('unavailable'));
        }
        return new Promise<PreviewItem>(() => {});
      };
      const draft = composerDraft('Plan.', ITEMS.slice(0, 3), read);
      await vi.advanceTimersByTimeAsync(1500);

      expect(chips(await draft)).toEqual([
        expect.objectContaining({
          documentId: 'channel-1',
          documentName: '',
          blockName: 'channel',
          blockParams: { channel_message_id: 'message-1' },
        }),
        expect.objectContaining({ documentId: 'thread-1', blockName: 'email' }),
        // A document whose type can't be read opens as a note.
        expect.objectContaining({ documentId: 'document-1', blockName: 'md' }),
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it('is the prompt alone when it is about nothing', async () => {
    expect(await composerDraft('Plan the offsite.', [], reader([]))).toBe(
      'Plan the offsite.'
    );
  });
});
