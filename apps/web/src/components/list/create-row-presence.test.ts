import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { COLLAPSE_DURATION } from '../ui/components/CollapseTransition';
import { createRowPresence } from './create-row-presence';

const noAnimation = Element.prototype.animate;

beforeEach(() => {
  vi.useFakeTimers();
  // The test DOM has no Web Animations; a stand-in lets rows move.
  Element.prototype.animate = vi.fn(() => ({ cancel() {} }) as Animation);
});
afterEach(() => {
  vi.useRealTimers();
  Element.prototype.animate = noAnimation;
});

function presenceOf(initial: string[]) {
  return createRoot((dispose) => {
    const [items, setItems] = createSignal(initial);
    const presence = createRowPresence({ items, key: (item) => item });
    return { presence, setItems, dispose };
  });
}

it('keeps closing rows in their place until the motion ends', () => {
  const { presence, setItems, dispose } = presenceOf(['a', 'b', 'c', 'd']);
  presence.arm();
  setItems(['a', 'd']);
  expect(presence.rows()).toEqual(['a', 'b', 'c', 'd']);
  vi.advanceTimersByTime(COLLAPSE_DURATION + 50);
  expect(presence.rows()).toEqual(['a', 'd']);
  dispose();
});

it('drops rows at once when no toggle armed it', () => {
  const { presence, setItems, dispose } = presenceOf(['a', 'b', 'c']);
  setItems(['a', 'c']);
  expect(presence.rows()).toEqual(['a', 'c']);
  dispose();
});

it('does not animate a later change after a toggle that changed nothing', async () => {
  const { presence, setItems, dispose } = presenceOf(['a', 'b']);
  presence.arm();
  await Promise.resolve();
  setItems(['a']);
  expect(presence.rows()).toEqual(['a']);
  dispose();
});

it('drops rows at once where the browser cannot animate them', () => {
  Element.prototype.animate = noAnimation;
  const { presence, setItems, dispose } = presenceOf(['a', 'b', 'c']);
  presence.arm();
  setItems(['a', 'c']);
  expect(presence.rows()).toEqual(['a', 'c']);
  dispose();
});

it('stops closing a row that comes back before its close ends', () => {
  const { presence, setItems, dispose } = presenceOf(['a', 'b']);
  const element = document.createElement('div');
  createRoot(() => presence.ref(element, 'b'));
  document.body.append(element);
  presence.arm();
  setItems(['a']);
  expect(element.inert).toBe(true);
  presence.arm();
  setItems(['a', 'b']);
  expect(presence.rows()).toEqual(['a', 'b']);
  expect(element.inert).toBe(false);
  element.remove();
  dispose();
});
