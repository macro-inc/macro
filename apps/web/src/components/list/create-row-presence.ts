import {
  COLLAPSE_DURATION,
  COLLAPSE_EASING,
} from '@ui/components/CollapseTransition';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';

type Exit<T> = { item: T; after: string | undefined };

/** Rows move only where the browser can animate them and motion is welcome. */
const movesRows = () =>
  typeof Element.prototype.animate === 'function' &&
  window.matchMedia?.('(prefers-reduced-motion: reduce)').matches !== true;

/**
 * Open and close motion for the rows of a virtual list, as
 * `CollapseTransition` gives a disclosure body: rows that a disclosure adds
 * grow from no height and fade in, and rows it removes shrink and fade out
 * before they leave. The list measures each row as it grows or shrinks, so
 * the rows under them move with them.
 *
 * Call `arm` just before a change that opens or closes something; only the
 * next change of `items` moves. `rows` is what the list draws: `items` with
 * the rows on their way out still in place. Each drawn row's element calls
 * `ref` with its key.
 */
export function createRowPresence<T>(options: {
  items: Accessor<readonly T[]>;
  key: (item: T) => string;
}) {
  let armed = false;
  let drawn: readonly T[] = [];
  let entering = new Set<string>();
  const exits = new Map<string, Exit<T>>();
  /** The close motion of each row whose element has started to close. */
  const closing = new Map<string, Animation>();
  /** Rows that came back before their close ended. */
  let reopened: string[] = [];
  const elements = new Map<string, HTMLElement>();
  const [settled, setSettled] = createSignal(0);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const settleLater = () => {
    clearTimeout(timer);
    timer = setTimeout(() => {
      entering = new Set();
      exits.clear();
      closing.clear();
      setSettled((count) => count + 1);
    }, COLLAPSE_DURATION + 20);
  };
  onCleanup(() => clearTimeout(timer));

  const rows = createMemo(() => {
    settled();
    const next = options.items();
    const nextKeys = new Set(next.map(options.key));
    if (armed && movesRows()) {
      armed = false;
      const drawnKeys = new Set(drawn.map(options.key));
      entering = new Set(
        next.map(options.key).filter((key) => !drawnKeys.has(key))
      );
      let after: string | undefined;
      for (const item of drawn) {
        const key = options.key(item);
        if (nextKeys.has(key)) after = key;
        else if (!exits.has(key)) exits.set(key, { item, after });
      }
      settleLater();
    }
    armed = false;
    for (const key of [...exits.keys()]) {
      if (!nextKeys.has(key)) continue;
      exits.delete(key);
      reopened.push(key);
    }
    if (exits.size === 0) {
      drawn = next;
      return next;
    }
    const exitsAfter = new Map<string | undefined, T[]>();
    for (const { item, after } of exits.values()) {
      const list = exitsAfter.get(after);
      if (list) list.push(item);
      else exitsAfter.set(after, [item]);
    }
    const merged: T[] = [...(exitsAfter.get(undefined) ?? [])];
    for (const item of next) {
      merged.push(item);
      merged.push(...(exitsAfter.get(options.key(item)) ?? []));
    }
    drawn = merged;
    return merged;
  });

  const animate = (element: HTMLElement, opening: boolean) => {
    const height = element.getBoundingClientRect().height;
    const open = { height: `${height}px`, opacity: 1, overflow: 'clip' };
    const closed = { height: '0px', opacity: 0, overflow: 'clip' };
    return element.animate(opening ? [closed, open] : [open, closed], {
      duration: COLLAPSE_DURATION,
      easing: COLLAPSE_EASING,
      fill: opening ? 'none' : 'forwards',
    });
  };

  // Rows on their way out are already drawn: they start to close once the
  // list has them in their place. A row that comes back stops closing.
  createEffect(
    on(rows, () => {
      for (const key of reopened) {
        closing.get(key)?.cancel();
        closing.delete(key);
        const element = elements.get(key);
        if (element) element.inert = false;
      }
      reopened = [];
      for (const key of exits.keys()) {
        if (closing.has(key)) continue;
        const element = elements.get(key);
        if (!element?.isConnected) continue;
        element.inert = true;
        closing.set(key, animate(element, false));
      }
    })
  );

  return {
    rows,
    /** The next change of `items` opens and closes rows with motion. */
    arm() {
      armed = true;
      // A toggle that changes nothing must not animate a later data change.
      queueMicrotask(() => {
        armed = false;
      });
    },
    ref(element: HTMLElement, key: string) {
      elements.set(key, element);
      onCleanup(() => {
        if (elements.get(key) === element) elements.delete(key);
      });
      if (entering.has(key)) {
        // Hidden until the row is laid out in the list, where its height
        // can be measured; then it grows from nothing before the next paint.
        element.style.height = '0px';
        element.style.opacity = '0';
        element.style.overflow = 'clip';
        requestAnimationFrame(() => {
          element.style.height = '';
          element.style.opacity = '';
          element.style.overflow = '';
          if (element.isConnected) animate(element, true);
        });
      }
    },
  };
}
