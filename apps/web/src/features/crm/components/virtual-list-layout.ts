import { vi } from 'vitest';

/**
 * jsdom has no layout, so a virtua list would render no rows: give elements
 * an offset parent, a listbox a 240px-tall viewport and each row 32px. Undo
 * with `vi.restoreAllMocks()` and `vi.unstubAllGlobals()`.
 */
export function layOutVirtualLists() {
  vi.spyOn(HTMLElement.prototype, 'offsetParent', 'get').mockReturnValue(
    document.body
  );
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly callback: ResizeObserverCallback) {}
      observe(target: Element) {
        queueMicrotask(() =>
          this.callback(
            [
              {
                target,
                contentRect: {
                  width: 288,
                  height: target.matches('[role="listbox"]') ? 240 : 32,
                },
              } as ResizeObserverEntry,
            ],
            this
          )
        );
      }
      unobserve() {}
      disconnect() {}
    }
  );
}
