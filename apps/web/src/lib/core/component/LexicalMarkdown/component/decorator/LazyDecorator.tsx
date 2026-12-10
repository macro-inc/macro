import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  on,
  onCleanup,
  onMount,
  untrack,
} from 'solid-js';

/**
 * Wraps an expensive decorator in a viewport-gated placeholder. Renders the
 * cheap `placeholder` slot synchronously; calls `render` (instantiating the
 * heavy component) only once the wrapper intersects the viewport, then keeps
 * the upgraded content mounted to avoid flicker on small scrolls.
 * One shared `IntersectionObserver` services all instances in the document.
 */

const OBSERVER_OPTS: IntersectionObserverInit = {
  // Upgrade slightly before scrolling into view so users don't see a flash
  // of placeholder content.
  rootMargin: '400px 0px',
  threshold: 0,
};

const upgradeCallbacks = new WeakMap<Element, () => void>();
let sharedObserver: IntersectionObserver | undefined;
let sharedObserverCtor: typeof IntersectionObserver | undefined;

function getSharedObserver(): IntersectionObserver | undefined {
  if (typeof IntersectionObserver === 'undefined') return undefined;
  if (sharedObserver && sharedObserverCtor === IntersectionObserver) {
    return sharedObserver;
  }
  sharedObserverCtor = IntersectionObserver;
  sharedObserver = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      const cb = upgradeCallbacks.get(entry.target);
      if (cb) cb();
    }
  }, OBSERVER_OPTS);
  return sharedObserver;
}

export function LazyDecorator(props: {
  placeholder: JSX.Element;
  render: () => JSX.Element;
  eager?: boolean;
  onUpgrade?: () => void;
}): JSX.Element {
  const [intersected, setIntersected] = createSignal(Boolean(props.eager));
  const isUpgraded = createMemo(() => intersected() || Boolean(props.eager));
  let el: HTMLSpanElement | undefined;
  let observedBy: IntersectionObserver | undefined;
  let notifiedUpgrade = false;

  const finalizeUpgrade = () => {
    if (!intersected()) {
      setIntersected(true);
    }
    if (el) {
      observedBy?.unobserve(el);
      observedBy = undefined;
      upgradeCallbacks.delete(el);
    }
    if (!notifiedUpgrade) {
      notifiedUpgrade = true;
      untrack(() => props.onUpgrade?.());
    }
  };

  createEffect(
    on(isUpgraded, (ready) => {
      if (ready) {
        finalizeUpgrade();
      }
    })
  );

  onMount(() => {
    if (isUpgraded() || !el) return;
    const observer = getSharedObserver();
    if (!observer) {
      finalizeUpgrade();
      return;
    }
    observedBy = observer;
    upgradeCallbacks.set(el, finalizeUpgrade);
    observer.observe(el);
  });

  onCleanup(() => {
    if (!el) return;
    upgradeCallbacks.delete(el);
    observedBy?.unobserve(el);
    observedBy = undefined;
  });

  const content = createMemo(() =>
    isUpgraded() ? props.render() : props.placeholder
  );

  return (
    <span
      ref={(r) => {
        el = r;
      }}
      class="inline"
    >
      {content()}
    </span>
  );
}
