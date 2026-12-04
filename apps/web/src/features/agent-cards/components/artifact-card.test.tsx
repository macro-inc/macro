/**
 * @vitest-environment jsdom
 */
import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({
  openWithSplit: vi.fn(),
  touch: false,
  flagEnabled: true,
  addToHome: vi.fn(),
  /** The artifacts on the person's Home. */
  homeWidgets: [] as { documentId: string }[],
  /** The page's `macro:size` reporter, while a page is mounted. */
  reportHeight: undefined as ((height: number) => void) | undefined,
}));
const [preview, setPreview] = createSignal<Record<string, unknown>>({
  loading: true,
});

vi.mock('@app/features/block-artifact/components/artifact-surface', () => ({
  ArtifactSurface: (props: {
    documentId: string;
    host: string;
    interactive?: boolean;
    onContentHeight?: (height: number) => void;
  }) => {
    mocks.reportHeight = props.onContentHeight;
    return (
      <div
        data-testid="page"
        data-document={props.documentId}
        data-host={props.host}
        data-interactive={String(props.interactive)}
      />
    );
  },
}));
vi.mock('@queries/preview', () => ({
  useItemPreview: () => [preview],
}));
vi.mock('@core/component/ItemPreview', () => ({
  useItemPreviewData: () => ({
    item: preview,
    name: () => preview().name,
    targetType: () => 'artifact',
    onPreviewClick: vi.fn(),
  }),
}));
vi.mock('@core/component/EntityIcon', () => ({
  EntityIcon: (props: { targetType: string }) => (
    <i data-icon={props.targetType} />
  ),
}));
vi.mock('@app/features/block-artifact/queries/refresh', () => ({
  useRefreshes: () => ({ isSuccess: false }),
  lastRefreshedAt: () => undefined,
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: mocks.flagEnabled, loading: false }),
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => ({ openWithSplit: mocks.openWithSplit }),
}));
vi.mock('@core/mobile/isTouchDevice', () => ({
  isTouchDevice: () => mocks.touch,
}));
vi.mock(
  '@app/features/block-artifact/views/shared/home-widgets-available',
  () => ({ useHomeWidgetsAvailable: () => () => mocks.flagEnabled })
);
vi.mock('@app/features/block-artifact/queries/home-widgets', () => ({
  useHomeWidgets: () => ({ isSuccess: true, data: mocks.homeWidgets }),
}));
vi.mock('@app/features/block-artifact/views/shared/add-to-home', () => ({
  useAddToHome: () => ({
    pending: () => false,
    add: mocks.addToHome,
    pickAndAdd: vi.fn(),
  }),
}));

import { ArtifactCardMemoryProvider } from '../primitives/artifact-card-memory';
import { ItemCard } from './item-card';

/** The scroller observations made, so a test can scroll a card. */
let observers: {
  callback: IntersectionObserverCallback;
  options?: IntersectionObserverInit;
  disconnected: boolean;
}[] = [];

/** Report whether the card's page is near the visible transcript. */
function scrollNear(near: boolean) {
  const observer = observers.at(-1);
  if (!observer) throw new Error('nothing observed');
  observer.callback(
    [{ isIntersecting: near } as IntersectionObserverEntry],
    {} as IntersectionObserver
  );
}

const ARTIFACT = {
  loading: false,
  access: 'access',
  type: 'document',
  id: 'art-1',
  name: 'Pipeline board',
  rawName: 'Pipeline board',
  fileType: 'artifact',
};

beforeEach(() => {
  observers = [];
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      private readonly entry;
      constructor(
        callback: IntersectionObserverCallback,
        options?: IntersectionObserverInit
      ) {
        this.entry = { callback, options, disconnected: false };
        observers.push(this.entry);
      }
      observe() {}
      disconnect() {
        this.entry.disconnected = true;
      }
    }
  );
  // Elements are attached by the time a test looks; report them at once.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly callback: () => void) {}
      observe() {
        queueMicrotask(this.callback);
      }
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
  setPreview({ loading: true });
  mocks.touch = false;
  mocks.flagEnabled = true;
  mocks.homeWidgets = [];
  mocks.reportHeight = undefined;
});

describe('an artifact presented in chat', () => {
  it('shows its page inline once it scrolls near, as an embed', async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));

    await view.findByRole('button', { name: 'Hide page' });
    expect(view.getByText('Pipeline board')).toBeTruthy();
    expect(view.queryByTestId('page')).toBeNull();

    scrollNear(true);
    const page = view.getByTestId('page');
    expect(page.dataset.document).toBe('art-1');
    expect(page.dataset.host).toBe('embed');
    expect(page.dataset.interactive).toBe('true');
  });

  it('runs its page only while near the visible transcript, keeping its height', async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);
    mocks.reportHeight?.(480);
    const region = view.getByTestId('page').parentElement;

    scrollNear(false);
    expect(view.queryByTestId('page')).toBeNull();
    expect(region?.style.height).toBe('480px');

    scrollNear(true);
    expect(view.getByTestId('page')).toBeTruthy();
  });

  it('keeps its height and a hidden page when the transcript remounts its row', async () => {
    setPreview(ARTIFACT);
    const [rowMounted, setRowMounted] = createSignal(true);
    const view = render(() => (
      <ArtifactCardMemoryProvider>
        <Show when={rowMounted()}>
          <ItemCard item={{ type: 'document', id: 'art-1' }} />
        </Show>
      </ArtifactCardMemoryProvider>
    ));
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);
    mocks.reportHeight?.(480);

    setRowMounted(false);
    setRowMounted(true);
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);
    expect(view.getByTestId('page').parentElement?.style.height).toBe('480px');

    fireEvent.click(view.getByRole('button', { name: 'Hide page' }));
    setRowMounted(false);
    setRowMounted(true);
    expect(await view.findByRole('button', { name: 'Show page' })).toBeTruthy();
    expect(view.queryByTestId('page')).toBeNull();
  });

  it('follows the page height, within the chat maximum', async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);
    const region = view.getByTestId('page').parentElement;
    expect(region?.style.height).toBe('320px');

    mocks.reportHeight?.(212.4);
    expect(region?.style.height).toBe('213px');

    mocks.reportHeight?.(5000);
    expect(region?.style.height).toBe('640px');
  });

  it('hides and shows its page from the header', async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);

    fireEvent.click(view.getByRole('button', { name: 'Hide page' }));
    expect(view.queryByTestId('page')).toBeNull();
    expect(view.getByText('Pipeline board')).toBeTruthy();

    fireEvent.click(view.getByRole('button', { name: 'Show page' }));
    scrollNear(true);
    expect(view.getByTestId('page')).toBeTruthy();
  });

  it('opens beside the conversation in a new split', async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });

    fireEvent.click(
      view.getByRole('button', { name: 'Open beside the conversation' })
    );
    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'artifact', id: 'art-1' },
      { preferNewSplit: true, activate: true }
    );
  });

  it("adds it to Home only on the person's click, and not once it is there", async () => {
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });
    expect(mocks.addToHome).not.toHaveBeenCalled();

    fireEvent.click(view.getByRole('button', { name: 'Add to Home' }));
    expect(mocks.addToHome).toHaveBeenCalledWith('art-1', { source: 'chat' });

    cleanup();
    mocks.homeWidgets = [{ documentId: 'art-1' }];
    const again = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await again.findByRole('button', { name: 'Hide page' });
    expect(again.queryByRole('button', { name: 'Add to Home' })).toBeNull();
  });

  it('on touch, takes no input and opens on a tap', async () => {
    mocks.touch = true;
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    await view.findByRole('button', { name: 'Hide page' });
    scrollNear(true);
    expect(view.getByTestId('page').dataset.interactive).toBe('false');

    fireEvent.click(view.getByRole('button', { name: 'Open Pipeline board' }));
    expect(mocks.openWithSplit).toHaveBeenCalledWith(
      { type: 'artifact', id: 'art-1' },
      { preferNewSplit: true, activate: true }
    );
  });

  it('is a plain tile for a viewer who cannot open it, or once it is gone', () => {
    setPreview({
      loading: false,
      access: 'no_access',
      type: 'document',
      id: 'art-1',
    });
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    expect(view.getByText("Document · You don't have access")).toBeTruthy();

    setPreview({
      loading: false,
      access: 'does_not_exist',
      type: 'document',
      id: 'art-1',
    });
    expect(view.getByText('Document · Deleted')).toBeTruthy();
    expect(observers).toHaveLength(0);
    expect(view.queryByTestId('page')).toBeNull();
  });

  it('is a plain tile while artifacts are off', () => {
    mocks.flagEnabled = false;
    setPreview(ARTIFACT);
    const view = render(() => (
      <ItemCard item={{ type: 'document', id: 'art-1' }} />
    ));
    expect(view.queryByRole('button', { name: 'Hide page' })).toBeNull();
    expect(observers).toHaveLength(0);
  });
});
