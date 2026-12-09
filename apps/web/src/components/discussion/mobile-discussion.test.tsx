import { splitBackInterceptor } from '@components/app/split-layout/back-interceptor';
import { render, screen, waitFor } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MobileDiscussion } from './mobile-discussion';

let unmount: (() => void) | undefined;
let motionStyles: HTMLStyleElement;
/** The linked messages the sheet scrolled to, in order. */
let jumps: string[];
const scrollIntoView = Element.prototype.scrollIntoView;
beforeEach(() => {
  jumps = [];
  Element.prototype.scrollIntoView = function (this: HTMLElement) {
    if (this.dataset.messageId) jumps.push(this.dataset.messageId);
  };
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
  Element.prototype.scrollIntoView = scrollIntoView;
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
        content: () => (
          <>
            <p data-message-id="comment">Linked comment</p>
            <p data-message-id="reply">Another comment</p>
          </>
        ),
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

describe('MobileDiscussion and a linked comment', () => {
  it('lands on the comment once the sheet has finished opening', async () => {
    // Keep the open transition running, as it does on a phone until the
    // sheet reaches its height.
    motionStyles.remove();
    openAtComment().linkTo('comment');
    const sheet = (await screen.findByText('Linked comment')).closest(
      '[data-corvu-drawer-content]'
    );
    await waitFor(() => expect(sheet?.hasAttribute('data-opening')).toBe(true));
    expect(jumps).toEqual([]);

    sheet?.dispatchEvent(new Event('transitionend'));

    await waitFor(() => expect(jumps).toEqual(['comment']));
  });

  it('lands on a new link at once while the sheet rests open', async () => {
    const discussion = openAtComment();
    discussion.linkTo('comment');
    await waitFor(() => expect(jumps).toEqual(['comment']));

    discussion.linkTo('reply');

    await waitFor(() => expect(jumps).toEqual(['comment', 'reply']));
  });
});
