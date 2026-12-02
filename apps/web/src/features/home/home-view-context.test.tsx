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

  it('still brings the other split forward for a click or Enter', () => {
    const { view } = mount();
    view.openPreview(doc('doc-b'), { activate: true });
    const [target, , options] = mocks.canSelectPreview.mock.lastCall ?? [];
    expect(target).toMatchObject({ blockType: 'md', blockId: 'doc-b' });
    expect(options).not.toMatchObject({ keepActive: true });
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
