import { splitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MobileDiscussion } from './mobile-discussion';

let unmount: (() => void) | undefined;
let motionStyles: HTMLStyleElement;
beforeEach(() => {
  // The sheet waits for its open and close transitions, which jsdom never ends.
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '* { transition-duration: 0s; animation-name: none; }';
  document.head.append(motionStyles);
  // jsdom has no ResizeObserver; the sheet measures its content with one.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
});
afterEach(() => {
  unmount?.();
  unmount = undefined;
  motionStyles.remove();
  vi.unstubAllGlobals();
});

function openAtComment() {
  const [target, setTarget] = createSignal<string>();
  const view = render(() => (
    <MobileDiscussion
      conversation={{
        messages: () => [],
        targetId: target,
        targetRequestKey: () => undefined,
        pending: () => false,
        unavailable: () => false,
        failed: () => false,
        retry: () => {},
        content: () => <p>Linked comment</p>,
      }}
      parent={{ type: 'document', id: 'task' }}
      canWrite={false}
    />
  ));
  unmount = view.unmount;
  return { linkTo: setTarget };
}

describe('MobileDiscussion and Back', () => {
  it('leaves Back to the page while the sheet is closed', () => {
    openAtComment();
    expect(splitBackInterceptor()).toBeNull();
  });

  it('closes the sheet a comment link opened before Back leaves the page', async () => {
    const discussion = openAtComment();
    discussion.linkTo('comment');
    const sheet = (await screen.findByText('Linked comment')).closest(
      '[data-corvu-drawer-content]'
    );
    expect(sheet?.hasAttribute('data-open')).toBe(true);

    expect(splitBackInterceptor()?.()).toBe(true);

    await waitFor(() => expect(sheet?.hasAttribute('data-closed')).toBe(true));
    expect(splitBackInterceptor()).toBeNull();
  });
});
