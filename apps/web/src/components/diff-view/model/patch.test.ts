import type * as Pierre from '@pierre/diffs';
import type { FileDiffOptions } from '@pierre/diffs';
import { Checkbox } from '@ui';
import {
  createComponent,
  createContext,
  createSignal,
  onCleanup,
  useContext,
} from 'solid-js';
import { render } from 'solid-js/web';
import { describe, expect, it, vi } from 'vitest';
import { DiffView } from '../DiffView';
import { generatedChanges } from '../debug/fixtures';
import { PierreFileDiff } from '../pierre/PierreFileDiff';
import { StatusLetter } from '../StatusLetter';
import type { DiffFile } from './diff-file';
import { matchFilesToDiffs, parsePatch } from './patch';

const renderer = vi.hoisted(() => {
  let resolve: ((options: FileDiffOptions<string>) => void) | undefined;
  const ready = new Promise<FileDiffOptions<string>>((done) => {
    resolve = done;
  });
  return {
    ready,
    mounted: 0,
    capture: (options: FileDiffOptions<string>) => resolve?.(options),
  };
});

vi.mock('@pierre/diffs', async (importOriginal) => {
  const actual = await importOriginal<typeof Pierre>();
  return {
    ...actual,
    FileDiff: class {
      constructor(options: FileDiffOptions<string>) {
        renderer.mounted += 1;
        renderer.capture(options);
      }
      setOptions() {}
      render() {}
      setSelectedLines() {}
      setThemeType() {}
      cleanUp() {}
    },
  };
});

const PATCH = `diff --git a/src/a.ts b/src/a.ts
index 1111111..2222222 100644
--- a/src/a.ts
+++ b/src/a.ts
@@ -1,3 +1,3 @@
 const a = 1;
-const b = 2;
+const b = 3;
 export { a, b };
diff --git a/old.txt b/new.txt
similarity index 100%
rename from old.txt
rename to new.txt
`;

function file(overrides: Partial<DiffFile>): DiffFile {
  return {
    path: 'src/a.ts',
    kind: 'modified',
    additions: 1,
    deletions: 1,
    binary: false,
    patchOmitted: false,
    ...overrides,
  };
}

describe('parsePatch', () => {
  it('keys parsed files by their new path', () => {
    const diffs = parsePatch(PATCH);
    expect(diffs.get('src/a.ts')?.type).toBe('change');
    expect(diffs.get('src/a.ts')?.hunks).toHaveLength(1);
    expect(diffs.get('new.txt')?.type).toBe('rename-pure');
  });

  it('is empty for an empty patch', () => {
    expect(parsePatch('   \n').size).toBe(0);
  });
});

describe('matchFilesToDiffs', () => {
  it('pairs files with diffs and explains the ones without', () => {
    const diffs = parsePatch(PATCH);
    const entries = matchFilesToDiffs(
      [
        file({}),
        file({ path: 'img.png', kind: 'added', binary: true }),
        file({ path: 'big.json', patchOmitted: true }),
        file({ path: 'missing.ts' }),
        file({
          path: 'new.txt',
          previousPath: 'old.txt',
          kind: 'renamed',
          additions: 0,
          deletions: 0,
        }),
      ],
      diffs
    );
    expect(entries[0]!.diff?.name).toBe('src/a.ts');
    expect(entries[1]!.note).toBe('Binary file');
    expect(entries[2]!.note).toBe('Diff left out to fit the size budget');
    expect(entries[3]!.note).toBe('No diff text for this file');
    expect(entries[4]!.diff?.type).toBe('rename-pure');
  });
});

describe('diff annotation ownership', () => {
  it('keeps provider context and cleanup when Pierre renders after the mount turn', async () => {
    const diff = parsePatch(PATCH).get('src/a.ts');
    if (!diff) throw new Error('Missing parsed fixture');
    const Context = createContext<string>();
    const cleaned = vi.fn();
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(Context.Provider, {
          value: 'owned',
          get children() {
            return createComponent(PierreFileDiff, {
              path: 'src/a.ts',
              diff,
              diffStyle: 'unified',
              themeType: 'dark',
              annotations: [],
              selection: undefined,
              renderAnnotation: () => {
                const value = useContext(Context);
                onCleanup(cleaned);
                return value ?? 'missing';
              },
            });
          },
        }),
      container
    );
    try {
      const options = await renderer.ready;
      if (!options.renderAnnotation)
        throw new Error('Missing annotation renderer');
      const element = options.renderAnnotation({
        side: 'additions',
        lineNumber: 1,
        metadata: 'example',
      });
      expect(element?.textContent).toBe('owned');
    } finally {
      dispose();
      container.remove();
    }
    expect(cleaned).toHaveBeenCalledOnce();
  });
});

describe('diff scroll owner', () => {
  it('uses the host page for viewport gating and releases its anchor on page input', async () => {
    vi.useFakeTimers();
    const roots: (Element | Document | null | undefined)[] = [];
    const disconnect = vi.fn();
    vi.stubGlobal(
      'IntersectionObserver',
      class {
        constructor(
          _callback: IntersectionObserverCallback,
          options?: IntersectionObserverInit
        ) {
          roots.push(options?.root);
        }
        observe() {}
        unobserve() {}
        disconnect = disconnect;
      }
    );
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const container = document.createElement('div');
    const page = document.createElement('div');
    const [active, setActive] = createSignal<string>();
    const previousScroll = Object.getOwnPropertyDescriptor(
      Element.prototype,
      'scrollIntoView'
    );
    const scrollIntoView = vi.fn();
    Object.defineProperty(Element.prototype, 'scrollIntoView', {
      configurable: true,
      value: scrollIntoView,
    });
    document.body.append(container);
    container.append(page);
    const add = vi.spyOn(page, 'addEventListener');
    const remove = vi.spyOn(page, 'removeEventListener');
    const dispose = render(
      () =>
        createComponent(DiffView.Root, {
          files: [file({})],
          patch: PATCH,
          diffStyle: 'unified',
          get active() {
            return active();
          },
          get children() {
            return createComponent(DiffView.Stack, {
              scrollElement: page,
              stickyOffset: '100px',
            });
          },
        }),
      page
    );
    try {
      await vi.advanceTimersByTimeAsync(20);
      expect(roots).toContain(page);
      expect(add).toHaveBeenCalledWith('scroll', expect.any(Function));
      expect(add).toHaveBeenCalledWith('wheel', expect.any(Function), {
        passive: true,
      });
      const card = page.querySelector('[data-path="src/a.ts"]');
      if (!(card instanceof HTMLElement)) throw new Error('Missing file card');
      vi.spyOn(card, 'getBoundingClientRect').mockReturnValue(
        new DOMRect(0, 100, 100, 100)
      );
      const header = card?.querySelector('header');
      expect(header?.style.top).toBe('100px');
      expect(
        card?.parentElement?.parentElement?.classList.contains(
          'overflow-y-auto'
        )
      ).toBe(false);
      setActive('src/a.ts');
      expect(scrollIntoView).toHaveBeenCalledWith({
        block: 'start',
        behavior: 'smooth',
      });
      page.dispatchEvent(new WheelEvent('wheel'));
      await vi.advanceTimersByTimeAsync(200);
      expect(scrollIntoView).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
      expect(remove).toHaveBeenCalledWith('scroll', expect.any(Function));
      expect(remove).toHaveBeenCalledWith('wheel', expect.any(Function));
      expect(disconnect).toHaveBeenCalled();
      add.mockRestore();
      remove.mockRestore();
      container.remove();
      if (previousScroll)
        Object.defineProperty(
          Element.prototype,
          'scrollIntoView',
          previousScroll
        );
      else Reflect.deleteProperty(Element.prototype, 'scrollIntoView');
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });

  it.each([
    { files: 60, releases: true },
    { files: 3, releases: false },
  ])(
    'mounts bodies near the viewport; $files files release far ones: $releases',
    async ({ files: fileCount, releases }) => {
      vi.useFakeTimers();
      const observers: {
        margin: string | undefined;
        callback: IntersectionObserverCallback;
      }[] = [];
      vi.stubGlobal(
        'IntersectionObserver',
        class {
          constructor(
            callback: IntersectionObserverCallback,
            options?: IntersectionObserverInit
          ) {
            observers.push({ margin: options?.rootMargin, callback });
          }
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      vi.stubGlobal(
        'ResizeObserver',
        class {
          observe() {}
          unobserve() {}
          disconnect() {}
        }
      );
      const measure = vi
        .spyOn(HTMLElement.prototype, 'getBoundingClientRect')
        .mockReturnValue(new DOMRect(0, 0, 100, 120));
      const page = document.createElement('div');
      document.body.append(page);
      const changes = generatedChanges(fileCount);
      const path = changes.files[0]?.path;
      if (!path) throw new Error('Missing generated file');
      const dispose = render(
        () =>
          createComponent(DiffView.Root, {
            files: changes.files,
            patch: changes.patch,
            diffStyle: 'unified',
            get children() {
              return createComponent(DiffView.Stack, { scrollElement: page });
            },
          }),
        page
      );
      // Near: the reveal margin; far: the release margin.
      const fire = (
        margin: string,
        entry: Partial<IntersectionObserverEntry>
      ) => {
        const observer = observers.find((item) => item.margin === margin);
        if (!observer) throw new Error(`Missing ${margin} observer`);
        observer.callback(
          [{ target: card(), ...entry } as IntersectionObserverEntry],
          {} as IntersectionObserver
        );
      };
      const card = () => {
        const element = page.querySelector(`[data-path="${path}"]`);
        if (!(element instanceof HTMLElement)) throw new Error('Missing card');
        return element;
      };
      const far = {
        isIntersecting: false,
        boundingClientRect: new DOMRect(0, 5_000, 100, 120),
        rootBounds: new DOMRect(0, -1_800, 100, 2_700),
      };
      const loading = () => card().querySelector('[role="status"]');
      try {
        await vi.advanceTimersByTimeAsync(20);
        const mountedBefore = renderer.mounted;
        // A card that passes before its turn in the queue never mounts.
        fire('400px 0px', { isIntersecting: true });
        fire('400px 0px', { isIntersecting: false });
        await vi.advanceTimersByTimeAsync(100);
        expect(renderer.mounted).toBe(mountedBefore);
        expect(loading()).not.toBeNull();

        fire('400px 0px', { isIntersecting: true });
        await vi.advanceTimersByTimeAsync(100);
        expect(renderer.mounted).toBe(mountedBefore + 1);
        expect(loading()).toBeNull();

        // A hidden tab (no box) keeps its bodies, as does a small stack;
        // in a large one distance releases them, leaving the measured height.
        fire('400px 0px', { isIntersecting: false });
        fire('200% 0px', { ...far, boundingClientRect: new DOMRect() });
        expect(renderer.mounted).toBe(mountedBefore + 1);
        fire('200% 0px', far);
        await vi.advanceTimersByTimeAsync(20);
        const spacer = card().querySelector<HTMLElement>(
          'div[style^="height"]'
        );
        if (!releases) {
          expect(spacer).toBeNull();
          return;
        }
        expect(spacer?.style.height).toBe('120px');
        expect(loading()).toBeNull();
        const slot = spacer?.parentElement;

        // As it comes back it shows a skeleton at that height, then mounts.
        fire('400px 0px', { isIntersecting: true });
        expect(spacer?.querySelector('[role="status"]')).not.toBeNull();
        await vi.advanceTimersByTimeAsync(100);
        expect(renderer.mounted).toBe(mountedBefore + 2);
        expect(spacer?.isConnected).toBe(false);

        // Once the person touches a body it stays mounted however far it goes.
        slot?.lastElementChild?.dispatchEvent(
          new Event('pointerdown', { bubbles: true })
        );
        fire('400px 0px', { isIntersecting: false });
        fire('200% 0px', far);
        await vi.advanceTimersByTimeAsync(100);
        expect(card().querySelector('div[style^="height"]')).toBeNull();
        expect(renderer.mounted).toBe(mountedBefore + 2);
      } finally {
        dispose();
        page.remove();
        measure.mockRestore();
        vi.unstubAllGlobals();
        vi.useRealTimers();
      }
    }
  );

  it('keeps an internal scroller for standalone Changes hosts', () => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const container = document.createElement('div');
    const dispose = render(
      () =>
        createComponent(DiffView.Root, {
          files: [],
          patch: '',
          diffStyle: 'unified',
          get children() {
            return createComponent(DiffView.Stack, {});
          },
        }),
      container
    );
    try {
      expect(
        container.firstElementChild?.classList.contains('overflow-y-auto')
      ).toBe(true);
    } finally {
      dispose();
      vi.unstubAllGlobals();
    }
  });
});

describe('diff header collapse', () => {
  it('toggles the opted-in header without stealing nested actions', async () => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const container = document.createElement('div');
    const focusWrapper = document.createElement('div');
    focusWrapper.tabIndex = -1;
    const groupWrapper = document.createElement('div');
    groupWrapper.setAttribute('role', 'group');
    container.append(focusWrapper);
    focusWrapper.append(groupWrapper);
    document.body.append(container);
    const copy = vi.fn();
    const navigate = vi.fn();
    const markViewed = vi.fn();
    const dispose = render(
      () =>
        createComponent(DiffView.Root, {
          files: [file({})],
          patch: '',
          diffStyle: 'unified',
          get children() {
            return createComponent(DiffView.Stack, {
              collapseOnHeaderClick: true,
              header: () => {
                const title = document.createElement('span');
                title.textContent = 'a.ts';
                title.dataset.fileTitle = '';
                const path = document.createElement('span');
                path.textContent = 'src/';
                path.dataset.filePath = '';
                const action = document.createElement('button');
                const icon = document.createElement('span');
                action.append(icon);
                action.addEventListener('click', copy);
                const link = document.createElement('a');
                link.href = '#file';
                link.addEventListener('click', (event) => {
                  event.preventDefault();
                  navigate();
                });
                return [
                  createComponent(DiffView.CollapseButton, {}),
                  createComponent(StatusLetter, { kind: 'modified' }),
                  title,
                  path,
                  action,
                  link,
                  createComponent(Checkbox, {
                    'aria-label': 'Viewed',
                    onChange: markViewed,
                    get children() {
                      return createComponent(Checkbox.Control, {});
                    },
                  }),
                ];
              },
            });
          },
        }),
      groupWrapper
    );
    try {
      await vi.advanceTimersByTimeAsync(20);
      const header = container.querySelector('header');
      const disclosure = header?.querySelector('button[aria-expanded]');
      const title = header?.querySelector('[data-file-title]');
      const path = header?.querySelector('[data-file-path]');
      const status = header?.querySelector('[aria-label="Modified"]');
      const copyIcon = header?.querySelector(
        'button:not([aria-expanded]) span'
      );
      const link = header?.querySelector('a');
      const checkboxControl = header?.querySelector('[role="group"] > div');
      if (
        !(header instanceof HTMLElement) ||
        !(disclosure instanceof HTMLButtonElement) ||
        !(title instanceof HTMLElement) ||
        !(path instanceof HTMLElement) ||
        !(status instanceof HTMLElement) ||
        !(copyIcon instanceof HTMLElement) ||
        !(link instanceof HTMLAnchorElement) ||
        !(checkboxControl instanceof HTMLElement)
      )
        throw new Error('Missing header controls');
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      title.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('false');
      path.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      status.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('false');
      header.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      copyIcon.click();
      expect(copy).toHaveBeenCalledOnce();
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      link.click();
      expect(navigate).toHaveBeenCalledOnce();
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      checkboxControl.click();
      expect(markViewed).toHaveBeenCalledWith(true);
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      disclosure.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('false');
    } finally {
      dispose();
      container.remove();
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });

  it('keeps disclosure-only behavior for existing hosts', async () => {
    vi.useFakeTimers();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
    const container = document.createElement('div');
    document.body.append(container);
    const dispose = render(
      () =>
        createComponent(DiffView.Root, {
          files: [file({})],
          patch: '',
          diffStyle: 'unified',
          get children() {
            return createComponent(DiffView.Stack, {});
          },
        }),
      container
    );
    try {
      await vi.advanceTimersByTimeAsync(20);
      const header = container.querySelector('header');
      const disclosure = header?.querySelector('button');
      if (!(header instanceof HTMLElement) || !disclosure)
        throw new Error('Missing default header');
      header.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('true');
      disclosure.click();
      expect(disclosure.getAttribute('aria-expanded')).toBe('false');
    } finally {
      dispose();
      container.remove();
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });
});

describe('diff style availability', () => {
  it('keeps Split disabled until the host has enough width', () => {
    const container = document.createElement('div');
    document.body.append(container);
    const [disabled, setDisabled] = createSignal(true);
    const [style, setStyle] = createSignal<'unified' | 'split'>('unified');
    const dispose = render(
      () =>
        createComponent(DiffView.StyleToggle, {
          get value() {
            return style();
          },
          get splitDisabled() {
            return disabled();
          },
          onChange: setStyle,
        }),
      container
    );
    try {
      const split = container.querySelector<HTMLInputElement>(
        'input[value="split"]'
      );
      if (!split) throw new Error('Missing Split option');
      expect(split.disabled).toBe(true);
      split.click();
      expect(style()).toBe('unified');
      setDisabled(false);
      const enabledSplit = container.querySelector<HTMLInputElement>(
        'input[value="split"]'
      );
      if (!enabledSplit) throw new Error('Missing enabled Split option');
      expect(enabledSplit.disabled).toBe(false);
      enabledSplit.click();
      expect(style()).toBe('split');
    } finally {
      dispose();
      container.remove();
    }
  });
});
