import type { PreviewSelection } from '@components/app/previewTarget';
import { cleanup, render } from '@solidjs/testing-library';
import { createStore } from 'solid-js/store';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  type HomeViewContext,
  HomeViewProvider,
  useHomeView,
} from './home-view-context';

const mocks = vi.hoisted(() => ({
  navigate: vi.fn(async (..._args: unknown[]) => {}),
  params: {} as Record<string, string | undefined>,
  /** The preview guard: claims a selection after the route changes. */
  selectPreview: vi.fn((..._args: unknown[]) => true),
  /** The preview guard's check before navigating. */
  canSelectPreview: vi.fn((..._args: unknown[]) => true),
}));

vi.mock('@app/lib/persistence', () => ({
  makePersistedState: <T,>(store: T) => store,
}));
vi.mock('./persistence', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./persistence')>()),
  createHomeViewPersistence: () => ({}),
}));
vi.mock('@app/lib/split-router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@app/lib/split-router')>()),
  useNavigate: () => mocks.navigate,
  useParams: () => mocks.params,
  createSearchParams: () => [{ tab: 'signal' }],
}));
vi.mock('@app/routes/routes', () => ({
  homeChannelRoute: { id: 'home-channel' },
  homeDocumentRoute: { id: 'home-document' },
  homePreviewRoute: { id: 'home-preview' },
  homeSplitRoute: { id: 'home' },
}));
vi.mock('@components/app/createPreviewSelectionGuard', () => ({
  createPreviewSelectionGuard: () =>
    Object.assign(mocks.selectPreview, {
      canSelect: mocks.canSelectPreview,
    }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({ handle: { id: 'home-panel' } }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user' }));
vi.mock('@core/mobile/inputModality', () => ({ isModality: () => false }));
vi.mock('./home-calendar-preview', () => ({
  useHomeCalendarPreview: () => ({
    calendarOpen: () => false,
    calendarEventId: () => undefined,
    calendarRefocus: () => 0,
    openCalendarEvent: () => true,
  }),
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const doc = (id: string) =>
  ({ type: 'document', id, fileType: 'md' }) as PreviewSelection;

function mount() {
  const [params, setParams] = createStore<Record<string, string | undefined>>(
    {}
  );
  mocks.params = params;
  let view!: HomeViewContext;
  function ReadContext() {
    view = useHomeView();
    return null;
  }
  render(() => (
    <HomeViewProvider>
      <ReadContext />
    </HomeViewProvider>
  ));
  return { view, setParams };
}

describe('an item another split already shows', () => {
  it('keeps the list split active for a preview that follows the keyboard', () => {
    const { view } = mount();
    // Arrowing onto the row, or moving on from a done, previews it.
    view.openPreview(doc('doc-b'));
    expect(mocks.canSelectPreview).toHaveBeenLastCalledWith(
      expect.objectContaining({ blockType: 'md', blockId: 'doc-b' }),
      undefined,
      { keepActive: true }
    );
  });

  it('hands the other split the keyboard for a click or Enter', () => {
    const { view } = mount();
    view.openPreview(doc('doc-b'), { activate: true });
    expect(mocks.canSelectPreview).toHaveBeenLastCalledWith(
      expect.objectContaining({ blockType: 'md', blockId: 'doc-b' }),
      undefined,
      { focus: true }
    );
  });

  it('keeps the list split active when Back reaches it', () => {
    const { setParams } = mount();
    setParams({ documentType: 'md', documentId: 'doc-a' });
    expect(mocks.selectPreview).toHaveBeenLastCalledWith(
      expect.objectContaining({ blockType: 'md', blockId: 'doc-a' }),
      undefined,
      { keepActive: true }
    );
  });
});

describe('the item the preview already shows', () => {
  it('stays as it is when the keyboard lands on it again', () => {
    const { view, setParams } = mount();
    setParams({ documentType: 'md', documentId: 'doc-a' });
    // Home on the first row, already highlighted, follows that row again.
    view.openPreview(doc('doc-a'));
    expect(view.previewNavigationRequest()).toBe(0);
    expect(mocks.navigate).not.toHaveBeenCalled();
  });

  it('gives way when the keyboard moves on to another item', () => {
    const { view, setParams } = mount();
    setParams({ documentType: 'md', documentId: 'doc-a' });
    view.openPreview(doc('doc-b'));
    expect(view.previewNavigationRequest()).toBe(0);
    expect(mocks.navigate).toHaveBeenLastCalledWith(
      expect.objectContaining({
        params: { documentType: 'md', documentId: 'doc-b' },
      }),
      expect.anything()
    );
  });

  it('is located again for a click or Enter', () => {
    const { view, setParams } = mount();
    setParams({ documentType: 'md', documentId: 'doc-a' });
    view.openPreview(doc('doc-a'), { activate: true });
    expect(view.previewNavigationRequest()).toBe(1);
    expect(mocks.navigate).not.toHaveBeenCalled();
  });
});

describe('New chat', () => {
  it('returns to the start pane and asks the composer to take focus', () => {
    const { view, setParams } = mount();
    setParams({ documentType: 'md', documentId: 'doc-a' });
    mocks.navigate.mockClear();
    view.startNewChat();
    expect(view.newChatFocusRequest()).toBe(1);
    expect(mocks.navigate).toHaveBeenCalledOnce();
    expect(mocks.navigate).toHaveBeenLastCalledWith(
      expect.objectContaining({
        route: { id: 'home' },
        params: {},
      }),
      expect.anything()
    );
  });

  it('asks the composer to take focus when the start pane is already showing', () => {
    const { view } = mount();
    expect(view.newChatFocusRequest()).toBe(0);
    view.startNewChat();
    expect(view.newChatFocusRequest()).toBe(1);
    view.startNewChat();
    expect(view.newChatFocusRequest()).toBe(2);
  });
});
