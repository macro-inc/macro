import { setSettingsTarget, settingsTarget } from '@core/signal/settingsTab';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { createSignal, For, Show } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SettingsPage, SettingsSection } from '../primitives';
import { SettingsSearchTarget } from './settings-search-target';

type LayoutBlock = { element: HTMLElement; height: number };

/**
 * Computes real vertical layout positions inside `[data-settings-page]` so
 * jsdom reproduces `[overflow-anchor:none]` scroll shifts when sections above
 * or inside a target mount, unmount, or resize.
 */
function installPageLayout(viewportHeight: number) {
  const resizeObservers = new Set<{
    targets: Set<Element>;
    callback: ResizeObserverCallback;
    instance: ResizeObserver;
  }>();

  vi.stubGlobal(
    'ResizeObserver',
    class implements ResizeObserver {
      private entry: {
        targets: Set<Element>;
        callback: ResizeObserverCallback;
        instance: ResizeObserver;
      };
      constructor(callback: ResizeObserverCallback) {
        this.entry = { targets: new Set(), callback, instance: this };
        resizeObservers.add(this.entry);
      }
      observe(target: Element) {
        this.entry.targets.add(target);
      }
      unobserve(target: Element) {
        this.entry.targets.delete(target);
      }
      disconnect() {
        this.entry.targets.clear();
        resizeObservers.delete(this.entry);
      }
    }
  );

  const heightOf = (el: HTMLElement): number => {
    const raw = el.getAttribute('data-layout-height');
    return raw ? Number(raw) : 0;
  };

  const pageTopAndHeight = (page: HTMLElement) => {
    const blocks: LayoutBlock[] = [];
    const header = page.querySelector<HTMLElement>('header');
    if (header) blocks.push({ element: header, height: 120 });
    const sectionsContainer = page.querySelector<HTMLElement>('header + div');
    if (sectionsContainer) {
      for (const child of Array.from(sectionsContainer.children)) {
        if (child instanceof HTMLElement) {
          const explicit = heightOf(child);
          const inner = Array.from(
            child.querySelectorAll<HTMLElement>('[data-layout-height]')
          ).reduce((sum, node) => sum + heightOf(node), 0);
          blocks.push({
            element: child,
            height: (explicit || inner) + 32,
          });
        }
      }
    }
    return blocks;
  };

  const docRectFor = (
    page: HTMLElement,
    el: HTMLElement
  ): { top: number; height: number } => {
    let cursor = 32;
    const blocks = pageTopAndHeight(page);
    for (const block of blocks) {
      if (block.element === el) {
        return { top: cursor, height: block.height - 32 };
      }
      if (block.element.contains(el)) {
        let offset = 0;
        for (const node of Array.from(
          block.element.querySelectorAll<HTMLElement>('[data-layout-height]')
        )) {
          const h = heightOf(node);
          if (node === el || node.contains(el)) {
            return { top: cursor + offset, height: h };
          }
          offset += h;
        }
        return { top: cursor, height: block.height - 32 };
      }
      cursor += block.height;
    }
    return { top: 0, height: 0 };
  };

  const totalHeight = (page: HTMLElement) =>
    32 +
    pageTopAndHeight(page).reduce((sum, block) => sum + block.height, 0) +
    96;

  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: HTMLElement) {
      const page = this.closest<HTMLElement>('[data-settings-page]');
      if (!page) {
        return new DOMRect(0, 0, 0, 0);
      }
      if (this === page) {
        return new DOMRect(0, 0, 960, viewportHeight);
      }
      const { top, height } = docRectFor(page, this);
      return new DOMRect(0, top - page.scrollTop, 960, height);
    }
  );

  Object.defineProperty(HTMLElement.prototype, 'scrollTo', {
    configurable: true,
    value(this: HTMLElement, options: ScrollToOptions | number, y?: number) {
      const requested =
        typeof options === 'number' ? (y ?? 0) : (options.top ?? 0);
      const maxScroll = Math.max(0, totalHeight(this) - viewportHeight);
      this.scrollTop = Math.max(0, Math.min(requested, maxScroll));
    },
  });

  const notifyResize = () => {
    for (const observer of resizeObservers) {
      if (observer.targets.size === 0) continue;
      observer.callback([], observer.instance);
    }
  };

  return { notifyResize };
}

function isCompletelyInViewport(page: HTMLElement, el: HTMLElement): boolean {
  const pageRect = page.getBoundingClientRect();
  const rect = el.getBoundingClientRect();
  return (
    rect.height > 0 &&
    rect.top >= pageRect.top &&
    rect.bottom <= pageRect.bottom
  );
}

const originalScrollTo = Object.getOwnPropertyDescriptor(
  HTMLElement.prototype,
  'scrollTo'
);

beforeEach(() => {
  setSettingsTarget(undefined);
});

afterEach(() => {
  setSettingsTarget(undefined);
  cleanup();
  if (originalScrollTo) {
    Object.defineProperty(HTMLElement.prototype, 'scrollTo', originalScrollTo);
  } else {
    Reflect.deleteProperty(HTMLElement.prototype, 'scrollTo');
  }
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('SettingsSearchTarget layout stability', () => {
  it('keeps the focused add-domain input in view when an async skeleton above it collapses', async () => {
    const layout = installPageLayout(700);
    const [loadingMemberAccess, setLoadingMemberAccess] = createSignal(true);

    setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });

    render(() => (
      <SettingsSearchTarget>
        <SettingsPage title="CRM">
          <Show when={loadingMemberAccess()}>
            <div data-layout-height="96">Loading member access</div>
          </Show>
          <SettingsSection title="Your email contribution">
            <div data-layout-height="240">Sharing on</div>
          </SettingsSection>
          <SettingsSection title="Blocked domains">
            <div data-layout-height="80">Header</div>
            <div data-layout-height="56">blocked.example.com</div>
            <div data-layout-height="44">
              <input aria-label="Domain to block for the team" />
            </div>
          </SettingsSection>
          <SettingsSection title="My blocked domains">
            <div data-layout-height="260">Personal</div>
          </SettingsSection>
          <SettingsSection title="Shared mailboxes">
            <div data-layout-height="220">Mailboxes</div>
          </SettingsSection>
          <SettingsSection title="Default stages for new pipelines">
            <div data-layout-height="420">Stages</div>
          </SettingsSection>
        </SettingsPage>
      </SettingsSearchTarget>
    ));

    const page = document.querySelector<HTMLElement>('[data-settings-page]')!;
    const input = screen.getByLabelText('Domain to block for the team');
    expect(document.activeElement).toBe(input);
    expect(isCompletelyInViewport(page, input)).toBe(true);

    // Suspense resolves to null (0px): removes 96px + 32px gap above Blocked domains.
    setLoadingMemberAccess(false);
    await Promise.resolve();
    layout.notifyResize();

    expect(document.activeElement).toBe(input);
    expect(isCompletelyInViewport(page, input)).toBe(true);
  });

  it('keeps the focused add-domain input in view when sections above or rows inside it grow', async () => {
    const layout = installPageLayout(500);
    const [memberAccessHeight, setMemberAccessHeight] = createSignal(96);
    const [domains, setDomains] = createSignal(['one.example.com']);

    setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });

    render(() => (
      <SettingsSearchTarget>
        <SettingsPage title="CRM">
          <div data-layout-height={String(memberAccessHeight())}>
            Who can use CRM
          </div>
          <SettingsSection title="Your email contribution">
            <div data-layout-height="200">Sharing on</div>
          </SettingsSection>
          <SettingsSection title="Blocked domains">
            <div data-layout-height="80">Header</div>
            <For each={domains()}>
              {(domain) => <div data-layout-height="56">{domain}</div>}
            </For>
            <div data-layout-height="44">
              <input aria-label="Domain to block for the team" />
            </div>
          </SettingsSection>
          <SettingsSection title="My blocked domains">
            <div data-layout-height="300">Personal</div>
          </SettingsSection>
        </SettingsPage>
      </SettingsSearchTarget>
    ));

    const page = document.querySelector<HTMLElement>('[data-settings-page]')!;
    const input = screen.getByLabelText('Domain to block for the team');
    expect(document.activeElement).toBe(input);
    expect(isCompletelyInViewport(page, input)).toBe(true);

    // Member access grows by +320px and 10 blocked domains load above the input (+560px).
    setMemberAccessHeight(416);
    setDomains(
      Array.from({ length: 10 }, (_, index) => `d${index}.example.com`)
    );
    await Promise.resolve();
    layout.notifyResize();

    expect(document.activeElement).toBe(input);
    expect(isCompletelyInViewport(page, input)).toBe(true);
  });

  it('stops re-scrolling once the user scrolls the page', async () => {
    const layout = installPageLayout(700);
    const [loadingMemberAccess, setLoadingMemberAccess] = createSignal(true);

    setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });

    render(() => (
      <SettingsSearchTarget>
        <SettingsPage title="CRM">
          <Show when={loadingMemberAccess()}>
            <div data-layout-height="96">Loading member access</div>
          </Show>
          <SettingsSection title="Your email contribution">
            <div data-layout-height="240">Sharing on</div>
          </SettingsSection>
          <SettingsSection title="Blocked domains">
            <div data-layout-height="80">Header</div>
            <div data-layout-height="44">
              <input aria-label="Domain to block for the team" />
            </div>
          </SettingsSection>
          <SettingsSection title="Default stages for new pipelines">
            <div data-layout-height="800">Stages</div>
          </SettingsSection>
        </SettingsPage>
      </SettingsSearchTarget>
    ));

    const page = document.querySelector<HTMLElement>('[data-settings-page]')!;
    fireEvent.wheel(page, { deltaY: 300 });
    page.scrollTop = 750;

    setLoadingMemberAccess(false);
    await Promise.resolve();
    layout.notifyResize();

    expect(page.scrollTop).toBe(750);
    expect(settingsTarget()).toBeUndefined();
  });

  it('clears the target when the reveal window ends or the page unmounts, and lets a later search result win', () => {
    vi.useFakeTimers();
    try {
      installPageLayout(700);
      const [searchResult, setSearchResult] = createSignal<{
        target: string;
      }>();

      setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });

      const { unmount } = render(() => (
        <SettingsSearchTarget result={searchResult()}>
          <SettingsPage title="CRM">
            <SettingsSection title="Blocked domains">
              <div data-layout-height="80">Header</div>
              <div data-layout-height="44">
                <input aria-label="Domain to block for the team" />
              </div>
            </SettingsSection>
            <SettingsSection title="My blocked domains">
              <div data-layout-height="260">Personal</div>
            </SettingsSection>
            <SettingsSection title="Default stages for new pipelines">
              <div data-layout-height="420">Stages</div>
            </SettingsSection>
          </SettingsPage>
        </SettingsSearchTarget>
      ));

      const input = screen.getByLabelText('Domain to block for the team');
      expect(document.activeElement).toBe(input);

      // Picking a search result while the reveal window is still active wins.
      setSearchResult({ target: 'my-blocked-domains' });
      const personal = document.querySelector<HTMLElement>(
        '[data-settings-target="my-blocked-domains"]'
      )!;
      expect(settingsTarget()).toBeUndefined();
      expect(document.activeElement).toBe(personal);

      // Opening with a target again clears once the 4s reveal window ends,
      // and a search result picked afterward wins too.
      setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });
      expect(document.activeElement).toBe(input);
      vi.advanceTimersByTime(4000);
      expect(settingsTarget()).toBeUndefined();

      setSearchResult({ target: 'default-stages-for-new-pipelines' });
      const stages = document.querySelector<HTMLElement>(
        '[data-settings-target="default-stages-for-new-pipelines"]'
      )!;
      expect(document.activeElement).toBe(stages);

      // Unmounting the page that consumed a target clears it immediately.
      setSettingsTarget({ target: 'blocked-domains', focusSelector: 'input' });
      expect(document.activeElement).toBe(input);
      unmount();
      expect(settingsTarget()).toBeUndefined();
    } finally {
      vi.useRealTimers();
    }
  });
});
