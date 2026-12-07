import type { SplitHandle } from '@components/app/split-layout/layoutManager';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createSuggestionActions, openSuggestion } from './suggestion-actions';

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
