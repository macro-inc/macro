import { fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ArtifactItem } from '../core/gallery';
import { createPreviewSlotPool } from '../primitives/create-preview-slots';
import { GalleryCard } from './gallery-entry';

// The page itself: what reaches the surface is what the test checks.
vi.mock('./artifact-surface', () => ({
  ArtifactSurface: (props: { documentId: string; preview?: boolean }) => (
    <div data-testid="page" data-preview={String(props.preview === true)}>
      {props.documentId}
    </div>
  ),
}));
vi.mock('@solid-primitives/resize-observer', () => ({
  createElementSize: () => ({ width: 320, height: 200 }),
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

describe('GalleryCard', () => {
  beforeEach(() => {
    vi.stubGlobal('IntersectionObserver', FakeIntersectionObserver);
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  });
  afterEach(() => {
    observed.clear();
    vi.unstubAllGlobals();
  });

  it('runs the preview only while in view and within the page’s slots', async () => {
    const slots = createPreviewSlotPool(1);
    render(() => (
      <>
        <GalleryCard
          item={item('a')}
          remixing={false}
          slots={slots}
          onOpen={() => {}}
          onRemix={() => {}}
        />
        <GalleryCard
          item={item('b')}
          remixing={false}
          slots={slots}
          onOpen={() => {}}
          onRemix={() => {}}
        />
      </>
    ));
    await vi.waitFor(() => expect(observed.size).toBe(2));
    expect(screen.queryByTestId('page')).toBeNull();

    scroll(true);
    const pages = await screen.findAllByTestId('page');
    // One slot: the first card runs its page, the second waits.
    expect(pages.map((page) => page.textContent)).toEqual(['a']);
    expect(pages[0]?.dataset.preview).toBe('true');

    scroll(false);
    await vi.waitFor(() => expect(screen.queryByTestId('page')).toBeNull());
  });

  it('opens the artifact from a click on its preview', async () => {
    const onOpen = vi.fn();
    render(() => (
      <GalleryCard
        item={item('a')}
        remixing={false}
        slots={createPreviewSlotPool()}
        onOpen={onOpen}
        onRemix={() => {}}
      />
    ));
    const card = screen.getByRole('article', { name: 'Artifact a' });
    const preview = card.querySelector('[aria-hidden="true"] button');
    expect(preview).not.toBeNull();
    if (preview) fireEvent.click(preview);
    expect(onOpen).toHaveBeenCalledWith(false);
  });
});
