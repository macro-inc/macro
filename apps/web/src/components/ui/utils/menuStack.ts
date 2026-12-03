import {
  type Accessor,
  createComponent,
  createContext,
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  onCleanup,
  useContext,
} from 'solid-js';

type MenuStackContextValue = {
  mount: Accessor<HTMLElement | undefined>;
  zIndex: Accessor<number>;
};

const MenuStackContext = createContext<MenuStackContextValue>();
export const MenuStackProvider = MenuStackContext.Provider;
/** Keep portal stacking separate from a menu's visual Layer depth. */
export function createMenuStack() {
  const parent = useContext(MenuStackContext);
  const [element, setElement] = createSignal<HTMLElement>();
  const [mounted, setMounted] = createSignal<{
    element: HTMLElement;
    positioner: HTMLElement;
    mount: HTMLElement;
    zIndex: number;
  }>();
  const zIndex = createMemo(() =>
    Math.max(mounted()?.zIndex ?? 0, parent ? parent.zIndex() + 1 : 0)
  );
  const context: MenuStackContextValue = {
    mount: () => mounted()?.mount,
    zIndex,
  };

  createEffect(() => {
    const content = element();
    if (!content) return;
    let cancelled = false;
    // Solid can move existing content to a new portal container without calling
    // its ref again. Watch only that container's children while it is attached.
    const update = () => {
      if (cancelled) return;
      const previous = mounted();
      observer.disconnect();
      if (!content.isConnected) {
        // A new or retargeted host can be attached after its content. Closed
        // menus must not leave a document-wide attachment observer running.
        if (!content.hasAttribute('data-closed')) {
          observer.observe(content.ownerDocument, {
            childList: true,
            subtree: true,
          });
          observer.observe(content, {
            attributes: true,
            attributeFilter: ['data-closed'],
          });
        }
        return;
      }
      const positioner = content.closest<HTMLElement>(
        '[data-popper-positioner]'
      );
      const mount = positioner?.parentElement;
      if (!positioner || !mount) return;
      observer.observe(mount, { childList: true });
      if (previous?.element === content && previous.mount === mount) return;
      const baseline =
        previous?.element === content
          ? previous.zIndex
          : Number.parseInt(getComputedStyle(content).zIndex, 10);
      setMounted({
        element: content,
        positioner,
        mount,
        zIndex: Number.isFinite(baseline) ? baseline : 0,
      });
    };
    const observer = new MutationObserver(update);
    // Portal refs run before insertion. Read the actual host and CSS afterward.
    queueMicrotask(update);
    onCleanup(() => {
      cancelled = true;
      observer.disconnect();
    });
  });

  createEffect(() => {
    const current = mounted();
    if (!parent || !current || current.element !== element()) return;
    // Kobalte copies the content's z-index onto its transformed positioner.
    // Update both; a queued Kobalte copy then preserves the same ordering.
    const index = String(zIndex());
    current.element.style.zIndex = index;
    current.positioner.style.zIndex = index;
  });

  return { context, parentMount: () => parent?.mount(), setElement };
}

/** Register a custom menu without replacing its content or interaction model. */
export function MenuStack(props: {
  children: (stack: ReturnType<typeof createMenuStack>) => JSX.Element;
}) {
  const stack = createMenuStack();
  return createComponent(MenuStackProvider, {
    value: stack.context,
    get children() {
      return props.children(stack);
    },
  });
}
