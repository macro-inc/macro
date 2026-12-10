import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import { DateSelector } from './date-selector';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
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
