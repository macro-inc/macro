/** Where an element shows, in viewport pixels. */
export type FlipPosition = { x: number; y: number };

/** An element's position after a change, and the keyed element it sits in. */
export type FlipLastPosition = FlipPosition & { parentKey?: string };

const MOTION: KeyframeAnimationOptions = { duration: 120, easing: 'ease-out' };

/** Less than half a pixel is no move. */
const near = (a: FlipPosition, b: FlipPosition) =>
  Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5;

/**
 * How far each element's position before a change is from its position
 * after it, by key: the offset a FLIP animation starts from. An element
 * inside another keyed element moves with that one, so its offset is only
 * what it moved inside it. Elements that are new, gone, or moved less than
 * half a pixel are left out.
 */
export function flipOffsets(
  first: ReadonlyMap<string, FlipPosition>,
  last: ReadonlyMap<string, FlipLastPosition>
): Map<string, FlipPosition> {
  const moved = (key: string | undefined) => {
    const from = key === undefined ? undefined : first.get(key);
    const to = key === undefined ? undefined : last.get(key);
    return from && to ? { x: from.x - to.x, y: from.y - to.y } : undefined;
  };
  const offsets = new Map<string, FlipPosition>();
  for (const [key, { parentKey }] of last) {
    const own = moved(key);
    if (!own) continue;
    const parent = moved(parentKey) ?? { x: 0, y: 0 };
    const offset = { x: own.x - parent.x, y: own.y - parent.y };
    if (near(offset, { x: 0, y: 0 })) continue;
    offsets.set(key, offset);
  }
  return offsets;
}

/**
 * Where each element's glide ends, by key: its position after a change,
 * measured from the keyed element it sits in when it has one. A glide that
 * is on its way to the same place needs no new start.
 */
export function flipDestinations(
  last: ReadonlyMap<string, FlipLastPosition>
): Map<string, FlipPosition> {
  const destinations = new Map<string, FlipPosition>();
  for (const [key, { x, y, parentKey }] of last) {
    const parent = parentKey === undefined ? undefined : last.get(parentKey);
    destinations.set(key, { x: x - (parent?.x ?? 0), y: y - (parent?.y ?? 0) });
  }
  return destinations;
}

/** A glide that is running, and where it ends (`flipDestinations`). */
type Glide = { animation: Animation; destination: FlipPosition };

/**
 * FLIP for the elements under `root` that carry a `data-flip-key`: call
 * `record` before a change to the DOM and `play` after it, and each element
 * that moved glides from where it was to where it is, with a transform
 * only.
 *
 * A change during a glide leaves alone each element that is still on its
 * way to the same place. An element whose place changed starts again from
 * where it shows, so it never jumps.
 *
 * An element's position is its own top left corner, or that of the element
 * with the same key in `data-flip-probe`. Use a probe when the keyed
 * element's box stays put and only its content shifts.
 *
 * An element carries `data-flip-gliding` while it glides. Gliding elements
 * pass over each other, so a stylesheet can give them a background that
 * hides what is under them.
 *
 * Nothing moves for a person who prefers reduced motion.
 */
export function createFlip(root: () => ParentNode | undefined) {
  const glides = new Map<HTMLElement, Glide>();
  let first: Map<string, FlipPosition> | undefined;

  const forget = (element: HTMLElement) => {
    glides.delete(element);
    delete element.dataset.flipGliding;
  };
  const stop = (element: HTMLElement) => {
    const glide = glides.get(element);
    if (!glide) return;
    forget(element);
    glide.animation.onfinish = null;
    glide.animation.cancel();
  };

  const keyed = (attribute: 'flipKey' | 'flipProbe') => {
    const selector =
      attribute === 'flipKey' ? '[data-flip-key]' : '[data-flip-probe]';
    const elements = new Map<string, HTMLElement>();
    for (const element of root()?.querySelectorAll<HTMLElement>(selector) ??
      []) {
      const key = element.dataset[attribute];
      if (key) elements.set(key, element);
    }
    return elements;
  };
  const keyedParent = (element: HTMLElement) =>
    element.parentElement?.closest<HTMLElement>('[data-flip-key]') ?? undefined;
  /** How far the running glides hold an element from its place right now. */
  const glideOffset = (element: HTMLElement | undefined): FlipPosition => {
    if (!element) return { x: 0, y: 0 };
    const outer = glideOffset(keyedParent(element));
    if (!glides.has(element)) return outer;
    const { m41, m42 } = new DOMMatrixReadOnly(
      getComputedStyle(element).transform
    );
    return { x: outer.x + m41, y: outer.y + m42 };
  };
  /** Where each keyed element shows, and its place: where it is without a glide. */
  const measure = () => {
    const probes = keyed('flipProbe');
    const targets = keyed('flipKey');
    const shown = new Map<string, FlipPosition>();
    const places = new Map<string, FlipLastPosition>();
    for (const [key, target] of targets) {
      const { x, y } = (probes.get(key) ?? target).getBoundingClientRect();
      const offset = glideOffset(target);
      shown.set(key, { x, y });
      places.set(key, {
        x: x - offset.x,
        y: y - offset.y,
        parentKey: keyedParent(target)?.dataset.flipKey,
      });
    }
    return { shown, places, targets };
  };

  const glide = (
    element: HTMLElement,
    offset: FlipPosition,
    destination: FlipPosition
  ) => {
    const animation = element.animate(
      [
        { transform: `translate(${offset.x}px, ${offset.y}px)` },
        { transform: 'none' },
      ],
      MOTION
    );
    animation.onfinish = () => {
      if (glides.get(element)?.animation === animation) forget(element);
    };
    element.dataset.flipGliding = '';
    glides.set(element, { animation, destination });
  };

  return {
    /** Remembers where the elements show. Call it before the change. */
    record() {
      // A second change before `play` starts from the same positions.
      first ??= measure().shown;
    },
    /**
     * Starts each moved element at its recorded position and lets it glide.
     * `startsAs` names, by key, the elements that start at the recorded
     * position of another key instead: an element that takes the place of
     * one the change removed.
     */
    play(startsAs?: ReadonlyMap<string, string>) {
      const recorded = first;
      first = undefined;
      if (!recorded) return;
      const reducedMotion = window.matchMedia?.(
        '(prefers-reduced-motion: reduce)'
      ).matches;
      for (const element of [...glides.keys()]) {
        if (reducedMotion || !element.isConnected) stop(element);
      }
      if (reducedMotion) return;

      const { places, targets } = measure();
      const from = new Map(recorded);
      for (const [key, otherKey] of startsAs ?? []) {
        const start = recorded.get(otherKey);
        if (start) from.set(key, start);
      }
      const offsets = flipOffsets(from, places);
      for (const [key, destination] of flipDestinations(places)) {
        const target = targets.get(key);
        if (!target || typeof target.animate !== 'function') continue;
        const running = glides.get(target);
        const onItsWay =
          running &&
          near(running.destination, destination) &&
          !startsAs?.has(key);
        if (onItsWay) continue;
        stop(target);
        const offset = offsets.get(key);
        if (offset) glide(target, offset, destination);
      }
    },
  };
}
