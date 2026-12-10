import {
  createPriorityCollapser,
  type OverflowProbe,
} from '@app/components/priority-collapse/createPriorityCollapser';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createDetailTopBarCollapse } from './detail-top-bar-collapse';

describe('createDetailTopBarCollapse', () => {
  let rafQueue: Map<number, FrameRequestCallback>;
  let nextRafId: number;

  const flushRaf = () => {
    while (rafQueue.size > 0) {
      const entries = [...rafQueue.entries()];
      rafQueue.clear();
      for (const [, callback] of entries) callback(0);
    }
  };

  beforeEach(() => {
    rafQueue = new Map();
    nextRafId = 1;
    vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
      const id = nextRafId++;
      rafQueue.set(id, callback);
      return id;
    });
    vi.stubGlobal('cancelAnimationFrame', (id: number) => {
      rafQueue.delete(id);
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  function setup(options: {
    barWidth: number;
    titleWidth: number;
    hasNavigation?: boolean;
    hasCopyLink?: boolean;
    forcedCompactLocation?: boolean;
  }) {
    let barWidth = options.barWidth;
    let notify: (() => void) | undefined;

    return createRoot((dispose) => {
      const [hasNavigation, setHasNavigation] = createSignal(
        options.hasNavigation ?? true
      );
      const [hasCopyLink, setHasCopyLink] = createSignal(
        options.hasCopyLink ?? true
      );
      const [forcedCompactLocation, setForcedCompactLocation] = createSignal(
        options.forcedCompactLocation ?? false
      );
      let state!: ReturnType<typeof createDetailTopBarCollapse>;
      const [truncated, setTruncated] = createSignal(false);

      const probe: OverflowProbe = {
        measure: () => {
          // Mirrors `HeaderActionButton`'s `@max-[600px]/split-header` rule so
          // tests catch priority inversion or re-collapse across 600px.
          const effectiveLabelsHidden = state.labelsHidden() || barWidth <= 600;
          const tabsWidth = hasNavigation()
            ? state.compactTabs()
              ? 104
              : 204
            : 0;
          const actionsWidth =
            (effectiveLabelsHidden ? 92 : 222) +
            (hasCopyLink() && !state.copyLinkHidden() ? 28 : 0);
          const returnCrumbWidth = state.compactLocation() ? 24 : 112;
          const fixedBarChrome = 44 + 12 + actionsWidth;
          const availableWidth = Math.max(0, barWidth - fixedBarChrome);
          const rawRequired = returnCrumbWidth + options.titleWidth + tabsWidth;
          return {
            requiredWidth: truncated()
              ? Math.min(rawRequired, availableWidth)
              : rawRequired,
            availableWidth,
            retryWidth: barWidth,
          };
        },
        observe: (onChange) => {
          notify = onChange;
          onChange();
          return () => {
            notify = undefined;
          };
        },
      };

      const collapser = createPriorityCollapser(probe);
      state = createDetailTopBarCollapse(collapser, {
        hasNavigation,
        hasCopyLink,
        compactLocation: forcedCompactLocation,
      });
      collapser.register({
        id: 'truncate-last-resort',
        priority: Number.MAX_SAFE_INTEGER,
        reclaimSpaceOnExpand: true,
        collapsed: truncated,
        setCollapsed: (value) => setTruncated(value),
      });

      flushRaf();

      return {
        state,
        truncated,
        setHasNavigation: (next: boolean) => {
          setHasNavigation(next);
          notify?.();
          flushRaf();
        },
        setHasCopyLink: (next: boolean) => {
          setHasCopyLink(next);
          notify?.();
          flushRaf();
        },
        setForcedCompactLocation: (next: boolean) => {
          setForcedCompactLocation(next);
          notify?.();
          flushRaf();
        },
        resize: (nextWidth: number) => {
          barWidth = nextWidth;
          notify?.();
          flushRaf();
        },
        dispose,
      };
    });
  }

  it('never re-collapses tabs when widening across the 600px action-label breakpoint', () => {
    // Short-titled project at 590px: CSS hides action labels (`<= 600px`), tabs fit as text.
    const harness = setup({ barWidth: 590, titleWidth: 90 });
    try {
      expect(harness.state.compactTabs()).toBe(false);

      // Widening across 600px keeps tabs expanded; measured priority 1 keeps action labels hidden instead.
      harness.resize(620);
      expect(harness.state.labelsHidden()).toBe(true);
      expect(harness.state.compactTabs()).toBe(false);
    } finally {
      harness.dispose();
    }
  });

  it('collapses action labels and tabs before breadcrumb or title in a 50/50 split', () => {
    // 684px bar (~1440px 50/50 split) with a 260px title+menu group.
    const harness = setup({ barWidth: 684, titleWidth: 260 });
    try {
      expect(harness.state.labelsHidden()).toBe(true);
      expect(harness.state.compactTabs()).toBe(true);
      // Stops collapsing once the bar fits: copy link and return breadcrumb stay visible.
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactLocation()).toBe(false);
      expect(harness.truncated()).toBe(false);
    } finally {
      harness.dispose();
    }
  });

  it('cascades action labels -> tabs -> copy link -> compact return crumb -> title truncation and expands in reverse', () => {
    const harness = setup({ barWidth: 1000, titleWidth: 260 });
    try {
      expect(harness.state.labelsHidden()).toBe(false);
      expect(harness.state.compactTabs()).toBe(false);
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactLocation()).toBe(false);
      expect(harness.truncated()).toBe(false);

      // Step 1: action labels drop first while tabs stay text.
      harness.resize(800);
      expect(harness.state.labelsHidden()).toBe(true);
      expect(harness.state.compactTabs()).toBe(false);
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactLocation()).toBe(false);

      // Step 2: tabs collapse to icons next.
      harness.resize(680);
      expect(harness.state.labelsHidden()).toBe(true);
      expect(harness.state.compactTabs()).toBe(true);
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactLocation()).toBe(false);

      // Step 3: copy link hides before compacting the return breadcrumb.
      harness.resize(630);
      expect(harness.state.copyLinkHidden()).toBe(true);
      expect(harness.state.compactLocation()).toBe(false);

      // Step 4: return breadcrumb compacts to an arrow before title truncates.
      harness.resize(560);
      expect(harness.state.compactLocation()).toBe(true);
      expect(harness.truncated()).toBe(false);

      // Step 5: very narrow split engages last-resort title truncation.
      harness.resize(420);
      expect(harness.state.labelsHidden()).toBe(true);
      expect(harness.state.compactTabs()).toBe(true);
      expect(harness.state.copyLinkHidden()).toBe(true);
      expect(harness.state.compactLocation()).toBe(true);
      expect(harness.truncated()).toBe(true);

      // Growing back restores everything in reverse order.
      harness.resize(1000);
      expect(harness.truncated()).toBe(false);
      expect(harness.state.compactLocation()).toBe(false);
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactTabs()).toBe(false);
      expect(harness.state.labelsHidden()).toBe(false);
    } finally {
      harness.dispose();
    }
  });

  it('reactively registers and cleans up conditional collapse items', () => {
    const harness = setup({
      barWidth: 580,
      titleWidth: 260,
      hasNavigation: false,
      hasCopyLink: false,
      forcedCompactLocation: true,
    });
    try {
      expect(harness.state.compactTabs()).toBe(false);
      expect(harness.state.copyLinkHidden()).toBe(false);
      expect(harness.state.compactLocation()).toBe(true);

      harness.setHasNavigation(true);
      expect(harness.state.compactTabs()).toBe(true);

      harness.setHasNavigation(false);
      expect(harness.state.compactTabs()).toBe(false);

      harness.setForcedCompactLocation(false);
      expect(harness.state.compactLocation()).toBe(false);
    } finally {
      harness.dispose();
    }
  });
});
