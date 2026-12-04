import { queryClient } from '@queries/client';
import { fireEvent, render, screen } from '@solidjs/testing-library';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ArtifactItem } from '../core/gallery';
import { GalleryCard } from './gallery-entry';

const storage = vi.hoisted(() => ({ preview: vi.fn() }));

vi.mock('@service-storage/client', () => ({
  storageServiceClient: { artifacts: storage },
}));

/** Every observed card, and a way to scroll it in or out of view. */
const observed = new Map<Element, IntersectionObserverCallback>();
class FakeIntersectionObserver {
  constructor(private readonly callback: IntersectionObserverCallback) {}
  observe(element: Element) {
    observed.set(element, this.callback);
  }
  disconnect() {}
}

/** Reports each element once, after it is attached, as a browser would. */
class FakeResizeObserver {
  constructor(private readonly callback: ResizeObserverCallback) {}
  observe(_element: Element) {
    queueMicrotask(() => this.callback([], {} as ResizeObserver));
  }
  disconnect() {}
}

function scroll(inView: boolean) {
  for (const [element, callback] of observed) {
    callback(
      [
        {
          isIntersecting: inView,
          target: element,
        } as IntersectionObserverEntry,
      ],
      {} as IntersectionObserver
    );
  }
}

function item(id: string): ArtifactItem {
  return {
    documentId: id,
    name: `Artifact ${id}`,
    ownerId: 'ava',
    ownerName: 'Ava',
    updatedAt: '2026-12-01T09:00:00.000Z',
    mine: false,
  };
}

function renderCard(
  id: string,
  onOpen: (shiftKey: boolean) => void = () => {}
) {
  render(() => (
    <GalleryCard
      item={item(id)}
      remixing={false}
      onOpen={onOpen}
      onRemix={() => {}}
    />
  ));
  return screen.getByRole('article', { name: `Artifact ${id}` });
}

const WEBP = new Uint8Array([82, 73, 70, 70]);

describe('GalleryCard', () => {
  beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', FakeIntersectionObserver);
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
    vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:preview');
    vi.spyOn(URL, 'revokeObjectURL').mockReturnValue(undefined);
  });
  afterEach(() => {
    observed.clear();
    queryClient.clear();
    storage.preview.mockReset();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it('shows the stored picture of its page once near view', async () => {
    storage.preview.mockResolvedValue(ok(WEBP));
    const card = renderCard('a');
    await vi.waitFor(() => expect(observed.size).toBe(1));
    // Nothing is asked for while the card is out of view.
    expect(storage.preview).not.toHaveBeenCalled();
    expect(card.querySelector('img')).toBeNull();

    scroll(true);
    await vi.waitFor(() =>
      expect(card.querySelector('img')?.getAttribute('src')).toBe(
        'blob:preview'
      )
    );
    expect(storage.preview).toHaveBeenCalledWith('a');

    // Scrolled away, the picture stays.
    scroll(false);
    const image = card.querySelector('img');
    expect(image).not.toBeNull();

    // A picture the browser can't show leaves the placeholder.
    if (image) fireEvent.error(image);
    expect(card.querySelector('img')).toBeNull();
    expect(card.querySelector('[aria-hidden="true"] svg')).not.toBeNull();
  });

  it('keeps the placeholder when the artifact has no picture yet', async () => {
    storage.preview.mockResolvedValue(
      err([{ code: 'NOT_FOUND', message: 'Resource not found' }])
    );
    const card = renderCard('b');
    await vi.waitFor(() => expect(observed.size).toBe(1));
    scroll(true);
    await vi.waitFor(() => expect(storage.preview).toHaveBeenCalledTimes(1));
    await vi.waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(card.querySelector('img')).toBeNull();
    expect(card.querySelector('[aria-hidden="true"] svg')).not.toBeNull();
    // An answer, not a failure: it is not asked for again.
    expect(storage.preview).toHaveBeenCalledTimes(1);
  });

  it('opens the artifact from a click on its picture', async () => {
    storage.preview.mockResolvedValue(ok(WEBP));
    const onOpen = vi.fn();
    const card = renderCard('c', onOpen);
    await vi.waitFor(() => expect(observed.size).toBe(1));
    scroll(true);
    await vi.waitFor(() => expect(card.querySelector('img')).not.toBeNull());
    const preview = card.querySelector('[aria-hidden="true"] button');
    expect(preview).not.toBeNull();
    if (preview) fireEvent.click(preview);
    expect(onOpen).toHaveBeenCalledWith(false);
  });
});
