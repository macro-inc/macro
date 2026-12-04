import { lastFocusChangeAt, mountGlobalFocusListener } from '@app/signal/focus';
import { createRoot } from 'solid-js';
import { afterEach, expect, it } from 'vitest';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = '';
});

it('records when focus moved as the focus event happens', () => {
  dispose = createRoot((disposeRoot) => {
    mountGlobalFocusListener();
    return disposeRoot;
  });
  const input = document.createElement('input');
  document.body.append(input);

  const before = performance.now();
  input.focus();
  const focusedAt = lastFocusChangeAt();
  const after = performance.now();

  expect(focusedAt).toBeGreaterThanOrEqual(before);
  expect(focusedAt).toBeLessThanOrEqual(after);
});
