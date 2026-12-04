import { openChatWithInput } from '@app/features/chat/ChatWithAgentButton';
import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createSuggestionActions, openSuggestion } from './suggestion-actions';

const preview = vi.hoisted(() => ({
  item: {} as Record<string, unknown>,
  byId: {} as Record<string, Record<string, unknown>>,
}));

vi.mock('@queries/preview/preview', () => ({
  getItemPreview: async (entity: { id: string }) =>
    preview.byId[entity.id] ?? preview.item,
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

describe('opening a prompt in the composer', () => {
  beforeEach(() => {
    preview.item = { loading: false, access: 'no_access' };
    preview.byId = {};
    vi.mocked(openChatWithInput).mockClear();
  });

  /** The chips the composer would show, as the agent receives them. */
  function chips(draft: string) {
    return [
      ...draft.matchAll(/<m-document-mention>(.*?)<\/m-document-mention>/g),
    ].map(([, json]) => JSON.parse(json ?? ''));
  }

  it('types the prompt after the items it is about, attached as chat attaches them', async () => {
    preview.byId = {
      'channel-1': {
        id: 'channel-1',
        type: 'channel',
        access: 'access',
        loading: false,
        name: 'support',
        channelType: 'public',
      },
      'document-1': {
        id: 'document-1',
        type: 'document',
        access: 'access',
        loading: false,
        name: 'Launch plan',
        fileType: 'pdf',
      },
    };
    const { actions } = host();

    await actions.openComposer('Read the attached message and plan.', [
      { entityType: 'channel', entityId: 'channel-1', partId: 'message-1' },
      { entityType: 'email_thread', entityId: 'thread-1' },
      { entityType: 'document', entityId: 'document-1' },
      { entityType: 'agent_session', entityId: 'session-1' },
    ]);

    const draft = vi.mocked(openChatWithInput).mock.calls[0]?.[0] ?? '';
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
      }),
      expect.objectContaining({
        documentId: 'document-1',
        documentName: 'Launch plan',
        blockName: 'pdf',
      }),
    ]);
  });

  it('types the prompt alone when it is about nothing', async () => {
    const { actions } = host();

    await actions.openComposer('Plan the offsite.', []);

    expect(openChatWithInput).toHaveBeenCalledWith('Plan the offsite.');
  });
});
