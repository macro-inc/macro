import { FloatRegions } from '@components/app/mobile/float-regions/float-region-state';
import { setMobilePromptReach } from '@core/component/Toast/mobile-prompt-reach';
import { setVirtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { createScrollIntentTracker } from '@core/util/scroll-intent';
import { createMemo, createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { channelScrollInsets } from '../scroll-insets';

function scrollSurface(onUserIntent: () => void) {
  const tracker = createScrollIntentTracker(onUserIntent);
  const element = document.createElement('div');
  for (const [name, handler] of Object.entries(tracker.handlers)) {
    element.addEventListener(
      name.slice(2).toLowerCase(),
      handler as EventListener
    );
  }
  const dispatch = (type: string, properties: Record<string, unknown> = {}) =>
    element.dispatchEvent(Object.assign(new Event(type), properties));
  return { tracker, dispatch };
}

describe('createScrollIntentTracker', () => {
  it('does not cancel navigation for a touch tap with small finger movement', () => {
    const onUserIntent = vi.fn();
    const { dispatch } = scrollSurface(onUserIntent);
    dispatch('pointerdown', { pointerType: 'touch', clientY: 100 });
    dispatch('touchmove', { touches: [{ clientY: 98 }] });
    dispatch('pointerup', { pointerType: 'touch' });
    dispatch('touchend');
    expect(onUserIntent).not.toHaveBeenCalled();
  });

  it('tracks a native touch drag after the browser cancels pointer events', () => {
    const onUserIntent = vi.fn();
    const { tracker, dispatch } = scrollSurface(onUserIntent);
    dispatch('pointerdown', { pointerType: 'touch', clientY: 100 });
    // Native panning cancels Pointer Events; Touch Events continue until lift.
    dispatch('pointercancel', { pointerType: 'touch' });
    dispatch('touchmove', { touches: [{ clientY: 75 }] });
    expect(onUserIntent).toHaveBeenCalledOnce();
    expect(tracker.lastDirection()).toBe('down');
    expect(tracker.isUserInteracting(Date.now() + 1000)).toBe(true);
    dispatch('touchend');
    expect(tracker.isUserInteracting(Date.now() + 1000)).toBe(false);
  });

  it('keeps pagination intent through a fling and expires after native scrolling stops', () => {
    vi.useFakeTimers();
    try {
      const onUserIntent = vi.fn();
      const { tracker, dispatch } = scrollSurface(onUserIntent);
      dispatch('pointerdown', { pointerType: 'touch', clientY: 100 });
      dispatch('touchmove', { touches: [{ clientY: 150 }] });
      dispatch('touchend');
      for (let i = 0; i < 10; i++) {
        vi.advanceTimersByTime(100);
        tracker.observeScroll();
        expect(tracker.lastDirection()).toBe('up');
      }
      expect(onUserIntent).toHaveBeenCalledOnce();
      vi.advanceTimersByTime(301);
      expect(tracker.isUserInteracting()).toBe(false);
      tracker.observeScroll();
      expect(tracker.isUserInteracting()).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it('is not interacting by default', () => {
    const tracker = createScrollIntentTracker();
    expect(tracker.isUserInteracting()).toBe(false);
  });

  it('is interacting after markUserIntent', () => {
    const tracker = createScrollIntentTracker();
    tracker.markUserIntent('down');
    expect(tracker.isUserInteracting()).toBe(true);
  });

  it('stops interacting after timeout expires', () => {
    const tracker = createScrollIntentTracker();
    tracker.markUserIntent('down');
    const farFuture = Date.now() + 500;
    expect(tracker.isUserInteracting(farFuture)).toBe(false);
  });

  it('tracks last direction from markUserIntent', () => {
    const tracker = createScrollIntentTracker();
    expect(tracker.lastDirection()).toBe(undefined);

    tracker.markUserIntent('down');
    expect(tracker.lastDirection()).toBe('down');

    tracker.markUserIntent('up');
    expect(tracker.lastDirection()).toBe('up');
  });

  it('clears last direction after interaction expires', () => {
    const tracker = createScrollIntentTracker();
    tracker.markUserIntent('down');
    expect(tracker.lastDirection()).toBe('down');

    const farFuture = Date.now() + 500;
    expect(tracker.lastDirection(farFuture)).toBe(undefined);
  });
});

describe('channelScrollInsets', () => {
  afterEach(() => {
    FloatRegions.setHostHeight(0);
    setMobilePromptReach(0);
    setVirtualKeyboardVisible(false);
  });

  it('drops the prompt inset while the virtual keyboard is open and restores it when closed', () => {
    createRoot((dispose) => {
      try {
        FloatRegions.setHostHeight(140);
        setMobilePromptReach(166);
        setVirtualKeyboardVisible(false);

        const insets = createMemo(() =>
          channelScrollInsets({
            touch: () => true,
            topInset: () => 56,
            inCallPanel: false,
          })
        );

        expect(insets()).toEqual({ start: 56, end: 322 });

        // Keyboard opens: the dock hides and the keyboard covers the fixed prompt stack.
        FloatRegions.setHostHeight(62);
        setVirtualKeyboardVisible(true);
        expect(insets()).toEqual({ start: 56, end: 58 });

        // Keyboard closes: the prompt is visible above the composer again.
        FloatRegions.setHostHeight(140);
        setVirtualKeyboardVisible(false);
        expect(insets()).toEqual({ start: 56, end: 322 });
      } finally {
        dispose();
      }
    });
  });

  it('keeps the dock-only inset when no prompt shows, whether the keyboard is open or closed', () => {
    createRoot((dispose) => {
      try {
        FloatRegions.setHostHeight(140);
        setMobilePromptReach(0);
        setVirtualKeyboardVisible(false);

        const insets = createMemo(() =>
          channelScrollInsets({
            touch: () => true,
            topInset: () => 56,
            inCallPanel: false,
          })
        );

        expect(insets()).toEqual({ start: 56, end: 136 });

        FloatRegions.setHostHeight(62);
        setVirtualKeyboardVisible(true);
        expect(insets()).toEqual({ start: 56, end: 58 });
      } finally {
        dispose();
      }
    });
  });

  it('leaves call panels and desktop unaffected by the phone prompt', () => {
    FloatRegions.setHostHeight(140);
    setMobilePromptReach(166);
    setVirtualKeyboardVisible(false);

    expect(
      channelScrollInsets({
        touch: () => true,
        topInset: () => 56,
        inCallPanel: true,
      })
    ).toEqual({ start: 56, end: 136 });

    expect(
      channelScrollInsets({
        touch: () => false,
        topInset: () => 56,
        inCallPanel: false,
      })
    ).toEqual({ start: 0, end: 0 });
  });
});
