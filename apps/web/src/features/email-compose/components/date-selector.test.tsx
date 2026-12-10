import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { DateSelector } from './date-selector';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function renderSelector() {
  // The menu's search field takes focus once it is on screen.
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(
        private callback: (entries: { isIntersecting: boolean }[]) => void
      ) {}
      observe() {
        this.callback([{ isIntersecting: true }]);
      }
      disconnect() {}
    }
  );
  // Real browsers report "none" for an element with no CSS animation; jsdom
  // returns "", and the menu would wait forever for its exit animation.
  const nativeGetComputedStyle = window.getComputedStyle;
  vi.spyOn(window, 'getComputedStyle').mockImplementation((element, pseudo) => {
    const styles = nativeGetComputedStyle(element, pseudo);
    return new Proxy(styles, {
      get(target, prop, receiver) {
        if (prop === 'animationName') return target.animationName || 'none';
        const value = Reflect.get(target, prop, receiver);
        return typeof value === 'function' ? value.bind(target) : value;
      },
    });
  });
  const onOpen = vi.fn();
  const onClose = vi.fn();
  render(() => (
    <DateSelector
      onOpen={onOpen}
      onClose={onClose}
      triggerLabel="Choose send time"
      trigger={<span>Clock</span>}
    />
  ));
  return {
    onOpen,
    onClose,
    trigger: screen.getByRole('button', { name: 'Choose send time' }),
  };
}

// When this fails, a reply box opened from its send-time menu by keyboard is
// not told the menu opened, and a newer copy of its draft can remount the box
// and close the menu under the user.
it('reports the menu opening from Enter on its trigger, once, and not its closing', async () => {
  const { onOpen, onClose, trigger } = renderSelector();
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  expect(onOpen).toHaveBeenCalledOnce();
  expect(await screen.findAllByRole('option')).not.toHaveLength(0);

  fireEvent.keyDown(document.activeElement ?? trigger, { key: 'Escape' });
  await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  expect(onOpen).toHaveBeenCalledOnce();
});

// When this fails, closing the send-time menu with Escape leaves the keyboard
// on the page: the next Tab starts again from the top of the page.
it('gives the keyboard back to its trigger when Escape closes the menu', async () => {
  const { onClose, trigger } = renderSelector();
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  await screen.findAllByRole('option');
  await vi.waitFor(() => expect(document.activeElement).not.toBe(trigger));

  fireEvent.keyDown(document.activeElement ?? document.body, {
    key: 'Escape',
  });
  await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  await vi.waitFor(() => expect(document.activeElement).toBe(trigger));
});

async function openByKeyboard(trigger: HTMLElement) {
  trigger.focus();
  fireEvent.keyDown(trigger, { key: 'Enter' });
  await screen.findAllByRole('option');
  await vi.waitFor(() => expect(document.activeElement).not.toBe(trigger));
}

// The menu decides where focus goes a task after it closes.
function runCloseFocus() {
  vi.runOnlyPendingTimers();
  vi.runOnlyPendingTimers();
}

// When this fails, a click on the page beside the open menu sends the
// keyboard back to the clock instead of leaving it where the click put it.
it('leaves the keyboard where a press outside the menu put it', async () => {
  const { onClose, trigger } = renderSelector();
  const plain = document.createElement('p');
  plain.textContent = 'Plain text';
  document.body.append(plain);
  try {
    await openByKeyboard(trigger);
    vi.useFakeTimers();
    fireEvent.pointerDown(plain, { button: 0 });
    fireEvent.pointerUp(plain, { button: 0 });
    fireEvent.click(plain);
    (document.activeElement as HTMLElement | null)?.blur();
    runCloseFocus();
    expect(onClose).toHaveBeenCalled();
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    expect(document.activeElement).toBe(document.body);
  } finally {
    vi.useRealTimers();
    plain.remove();
  }
});

// When this fails, Tab out of the open menu reaches the next control and the
// menu's closing pulls the keyboard back to the clock.
it('leaves the keyboard on the control Tab moved it to', async () => {
  const { onClose, trigger } = renderSelector();
  const next = document.createElement('button');
  next.textContent = 'Next';
  document.body.append(next);
  try {
    await openByKeyboard(trigger);
    vi.useFakeTimers();
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: 'Tab',
    });
    next.focus();
    runCloseFocus();
    expect(onClose).toHaveBeenCalled();
    expect(screen.queryAllByRole('option')).toHaveLength(0);
    expect(document.activeElement).toBe(next);
  } finally {
    vi.useRealTimers();
    next.remove();
  }
});
