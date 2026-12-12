import { cleanup, render } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { CustomScrollbar } from './CustomScrollbar';

beforeEach(() => {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  });
  // A real observer reports each target once after it starts observing.
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly report: () => void) {}
      observe() {
        this.report();
      }
      disconnect() {}
    }
  );
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** A container ten times taller in content than in view. */
function overflowingContainer() {
  const container = document.createElement('div');
  Object.defineProperty(container, 'clientHeight', { value: 100 });
  Object.defineProperty(container, 'scrollHeight', { value: 1000 });
  document.body.append(container);
  return container;
}

function renderBar(props: Partial<Parameters<typeof CustomScrollbar>[0]> = {}) {
  const container = overflowingContainer();
  const result = render(() => (
    <CustomScrollbar scrollContainer={() => container} {...props} />
  ));
  vi.advanceTimersByTime(20);
  const thumb = () =>
    result.container.querySelector<HTMLElement>(
      '[data-custom-scrollbar] > div'
    );
  return { container, shown: () => !!thumb()?.hasAttribute('data-revealed') };
}

it('shows on scroll and hides after its delay by default', () => {
  const bar = renderBar({ hideDelay: 200 });
  expect(bar.shown()).toBe(false);

  bar.container.dispatchEvent(new Event('scroll'));
  expect(bar.shown()).toBe(true);

  vi.advanceTimersByTime(250);
  expect(bar.shown()).toBe(false);
});

it('reveals on hover only while hovered, then hides after its delay', () => {
  const bar = renderBar({ reveal: 'hover', hideDelay: 200 });

  bar.container.dispatchEvent(new Event('scroll'));
  expect(bar.shown()).toBe(false);

  bar.container.dispatchEvent(new Event('pointerenter'));
  expect(bar.shown()).toBe(true);

  bar.container.dispatchEvent(new Event('pointerleave'));
  vi.advanceTimersByTime(150);
  expect(bar.shown()).toBe(true);
  vi.advanceTimersByTime(100);
  expect(bar.shown()).toBe(false);
});

it('shows while a parent reveals it', () => {
  const [revealed, setRevealed] = createSignal(false);
  const bar = renderBar({
    reveal: 'hover',
    hideDelay: 0,
    get revealed() {
      return revealed();
    },
  });
  expect(bar.shown()).toBe(false);

  setRevealed(true);
  expect(bar.shown()).toBe(true);

  setRevealed(false);
  vi.advanceTimersByTime(1);
  expect(bar.shown()).toBe(false);
});
