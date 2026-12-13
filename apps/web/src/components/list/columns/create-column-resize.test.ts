import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createColumnResize } from './create-column-resize';

/** jsdom has no pointer events here: a mouse event with the pointer's id. */
class OnePointerEvent extends MouseEvent {
  readonly pointerId = 1;
}

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['requestAnimationFrame', 'cancelAnimationFrame'],
  });
});

let dispose = () => {};
afterEach(() => {
  dispose();
  dispose = () => {};
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/**
 * A handle for a column that is `startWidth` wide and takes 64px to 960px.
 * `log` is what the caller of the primitive hears, in order.
 */
function mountHandle(startWidth: number) {
  const log: string[] = [];
  const handle = document.createElement('div');
  document.body.append(handle);

  // Nor has it pointer capture.
  const captured = new Set<number>();
  handle.setPointerCapture = (id) => captured.add(id);
  handle.hasPointerCapture = (id) => captured.has(id);
  handle.releasePointerCapture = (id) => captured.delete(id);

  dispose = createRoot((disposeRoot) => {
    const resize = createColumnResize({
      minWidth: 64,
      maxWidth: 960,
      startWidth: () => startWidth,
      onPreview: (width) => log.push(`preview ${width}`),
      onCommit: (width) => log.push(`commit ${width}`),
    });
    handle.addEventListener('pointerdown', resize.onPointerDown);
    handle.addEventListener('pointermove', resize.onPointerMove);
    handle.addEventListener('pointerup', resize.onPointerUp);
    handle.addEventListener('pointercancel', resize.onPointerLost);
    handle.addEventListener('keydown', resize.onKeyDown);
    return disposeRoot;
  });

  const pointer = (type: string, clientX: number) =>
    handle.dispatchEvent(new OnePointerEvent(type, { clientX, bubbles: true }));
  return {
    log,
    captured,
    press: (clientX: number) => pointer('pointerdown', clientX),
    move: (clientX: number) => pointer('pointermove', clientX),
    release: (clientX: number) => pointer('pointerup', clientX),
    loseThePointer: () => pointer('pointercancel', 0),
    key: (key: string) =>
      handle.dispatchEvent(
        new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })
      ),
  };
}

it('previews the width under the pointer once per frame, then stores one width on release', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(510);
  handle.move(520.4);
  expect(handle.log).toEqual([]);

  vi.advanceTimersToNextFrame();
  handle.move(530);
  vi.advanceTimersToNextFrame();
  handle.release(536);

  expect(handle.log).toEqual(['preview 164', 'preview 174', 'commit 180']);
  expect(handle.captured.size).toBe(0);
});

it('draws nothing after the release: a frame still waiting is dropped', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(520);
  handle.release(520);
  vi.advanceTimersToNextFrame();

  expect(handle.log).toEqual(['commit 164']);
});

it.each([
  ['the minimum', -400, 64],
  ['the maximum', 2000, 960],
])('holds the width at %s', (_name, distance, width) => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(500 + distance);
  vi.advanceTimersToNextFrame();
  handle.release(500 + distance);

  expect(handle.log).toEqual([`preview ${width}`, `commit ${width}`]);
});

it('stores nothing on Escape, ends the preview, and keeps the Escape from every other handler', () => {
  const handle = mountHandle(144);
  const heardEscape = vi.fn();
  document.addEventListener('keydown', heardEscape, true);

  handle.press(500);
  handle.move(540);
  vi.advanceTimersToNextFrame();
  document.body.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
  );
  // The pointer is still down: the drag is over all the same.
  handle.move(560);
  vi.advanceTimersToNextFrame();
  handle.release(560);

  expect(handle.log).toEqual(['preview 184', 'preview undefined']);
  expect(heardEscape).not.toHaveBeenCalled();
  expect(handle.captured.size).toBe(0);

  // Once the drag is over, Escape is everyone's again.
  document.body.dispatchEvent(
    new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
  );
  expect(heardEscape).toHaveBeenCalledTimes(1);
  document.removeEventListener('keydown', heardEscape, true);
});

it('stores nothing when the drag loses its pointer', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(540);
  vi.advanceTimersToNextFrame();
  handle.loseThePointer();

  expect(handle.log).toEqual(['preview 184', 'preview undefined']);
});

it('stores nothing for a press, or for a drag back to where it began', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.release(500);
  handle.press(500);
  handle.move(540);
  vi.advanceTimersToNextFrame();
  handle.release(500);

  expect(handle.log).toEqual([
    'preview undefined',
    'preview 184',
    'preview undefined',
  ]);
});

it('previews nothing while the pointer is at the width the press began with', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(500);
  vi.advanceTimersToNextFrame();
  handle.move(500.4);
  vi.advanceTimersToNextFrame();
  expect(handle.log).toEqual([]);

  // Away and back: the preview it drew ends at the start width.
  handle.move(520);
  vi.advanceTimersToNextFrame();
  handle.move(500);
  vi.advanceTimersToNextFrame();
  expect(handle.log).toEqual(['preview 164', 'preview undefined']);
});

it('ends a drag when its owner is disposed', () => {
  const handle = mountHandle(144);

  handle.press(500);
  handle.move(540);
  vi.advanceTimersToNextFrame();
  dispose();
  handle.move(560);
  vi.advanceTimersToNextFrame();

  expect(handle.log).toEqual(['preview 184', 'preview undefined']);
});

it('makes the column 8px narrower on Left and 8px wider on Right, within its limits', () => {
  const handle = mountHandle(68);

  const right = handle.key('ArrowRight');
  handle.key('ArrowLeft');
  handle.key('ArrowDown');

  // Left stops at the minimum, 4px away. Right was this handle's key to take.
  expect(handle.log).toEqual(['commit 76', 'commit 64']);
  expect(right).toBe(false);
});
