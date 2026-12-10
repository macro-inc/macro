/**
 * @vitest-environment jsdom
 */

import {
  EMPTY_DESKTOP_PROMPT_REACH,
  setDesktopPromptReach,
} from '@core/component/Toast/desktop-prompt-reach';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createCalendarPanelPlacement } from './create-calendar-panel-placement';

function makeBox(rect: {
  left: number;
  top: number;
  width: number;
  height: number;
}) {
  const el = document.createElement('div');
  const domRect = new DOMRect(rect.left, rect.top, rect.width, rect.height);
  el.getBoundingClientRect = () => domRect;
  return el;
}

describe('createCalendarPanelPlacement desktop prompt clearance', () => {
  const originalInnerWidth = window.innerWidth;
  const originalInnerHeight = window.innerHeight;

  function setViewport(width: number, height: number) {
    Object.defineProperty(window, 'innerWidth', {
      configurable: true,
      writable: true,
      value: width,
    });
    Object.defineProperty(window, 'innerHeight', {
      configurable: true,
      writable: true,
      value: height,
    });
  }

  beforeEach(() => {
    setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    );
  });

  afterEach(() => {
    setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
    setViewport(originalInnerWidth, originalInnerHeight);
    vi.unstubAllGlobals();
  });

  it('lifts a bottom-right floating composer above the desktop prompt and restores full height on dismiss', () => {
    const viewports = [
      { width: 1280, height: 800 },
      { width: 1440, height: 900 },
      { width: 1600, height: 900 },
      { width: 1920, height: 1080 },
    ];
    const prompt = { bottom: 148, right: 400 };
    const composerHeight = 440;

    for (const viewport of viewports) {
      setViewport(viewport.width, viewport.height);
      const boundary = makeBox({
        left: 56,
        top: 0,
        width: viewport.width - 56,
        height: viewport.height,
      });
      const surface = makeBox({
        left: viewport.width - 500,
        top: viewport.height - composerHeight,
        width: 476,
        height: composerHeight,
      });
      const slotAnchor = new DOMRect(
        viewport.width - 140,
        viewport.height - 80,
        120,
        48
      );

      createRoot((dispose) => {
        try {
          const placement = createCalendarPanelPlacement({
            kind: 'composer',
            boundary: () => boundary,
            dock: () => undefined,
            surface: () => surface,
            anchor: () => slotAnchor,
            pinned: () => false,
            disabled: () => false,
            onPin: () => {},
            onUnpin: () => {},
          });

          // Without a prompt, the composer sits 16px above the viewport bottom.
          expect(placement.maxHeight()).toBe(viewport.height - 32);
          expect(placement.anchorRect().y + composerHeight).toBe(
            viewport.height - 16
          );

          // With the prompt showing, the composer stays 16px above the prompt's top edge.
          setDesktopPromptReach(prompt);
          const promptTop = viewport.height - prompt.bottom;
          expect(placement.maxHeight()).toBe(promptTop - 32);
          expect(placement.anchorRect().y + composerHeight).toBeLessThanOrEqual(
            promptTop - 16
          );

          // Dismissing the prompt gives the full height back immediately.
          setDesktopPromptReach(EMPTY_DESKTOP_PROMPT_REACH);
          expect(placement.maxHeight()).toBe(viewport.height - 32);
          expect(placement.anchorRect().y + composerHeight).toBe(
            viewport.height - 16
          );
        } finally {
          dispose();
        }
      });
    }
  });

  it('caps a tall expanded composer at 1280x800 so its footer stays above the prompt', () => {
    setViewport(1280, 800);
    setDesktopPromptReach({ bottom: 148, right: 400 });
    const boundary = makeBox({ left: 56, top: 0, width: 1224, height: 800 });
    const tallSurface = makeBox({
      left: 700,
      top: 16,
      width: 476,
      height: 700,
    });
    const slotAnchor = new DOMRect(1100, 620, 120, 48);

    createRoot((dispose) => {
      try {
        const placement = createCalendarPanelPlacement({
          kind: 'composer',
          boundary: () => boundary,
          dock: () => undefined,
          surface: () => tallSurface,
          anchor: () => slotAnchor,
          pinned: () => false,
          disabled: () => false,
          onPin: () => {},
          onUnpin: () => {},
        });

        // promptTop = 652; maxHeight = 652 - 32 = 620; top = 16 -> bottom = 636 (16px above 652).
        expect(placement.maxHeight()).toBe(620);
        expect(placement.anchorRect().y).toBe(16);
        expect(placement.anchorRect().y + placement.maxHeight()!).toBe(636);
      } finally {
        dispose();
      }
    });
  });

  it('does not shrink a composer in a left split pane clear of the bottom-right prompt', () => {
    setViewport(1600, 900);
    setDesktopPromptReach({ bottom: 148, right: 400 });
    const leftPane = makeBox({ left: 56, top: 0, width: 760, height: 900 });
    const surface = makeBox({ left: 300, top: 400, width: 476, height: 440 });
    const slotAnchor = new DOMRect(600, 820, 120, 48);

    createRoot((dispose) => {
      try {
        const placement = createCalendarPanelPlacement({
          kind: 'composer',
          boundary: () => leftPane,
          dock: () => undefined,
          surface: () => surface,
          anchor: () => slotAnchor,
          pinned: () => false,
          disabled: () => false,
          onPin: () => {},
          onUnpin: () => {},
        });

        expect(placement.maxHeight()).toBe(868);
        expect(placement.anchorRect().y + 440).toBe(884);
      } finally {
        dispose();
      }
    });
  });

  it('keeps floating event details clear of the desktop prompt as well', () => {
    setViewport(1600, 900);
    setDesktopPromptReach({ bottom: 148, right: 400 });
    const boundary = makeBox({ left: 56, top: 0, width: 1544, height: 900 });
    const surface = makeBox({ left: 1000, top: 400, width: 384, height: 360 });
    const chipAnchor = new DOMRect(1400, 700, 120, 48);

    createRoot((dispose) => {
      try {
        const placement = createCalendarPanelPlacement({
          kind: 'event-card',
          boundary: () => boundary,
          dock: () => undefined,
          surface: () => surface,
          anchor: () => chipAnchor,
          pinned: () => false,
          disabled: () => false,
          onPin: () => {},
          onUnpin: () => {},
        });

        expect(placement.maxHeight()).toBe(720);
        expect(placement.anchorRect().y + 360).toBeLessThanOrEqual(736);
      } finally {
        dispose();
      }
    });
  });
});
