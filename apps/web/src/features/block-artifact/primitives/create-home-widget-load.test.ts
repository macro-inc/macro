import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createWidgetLoad } from './create-home-widget-load';

describe('createWidgetLoad', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('fails a page that never says it is ready', () => {
    createRoot((dispose) => {
      const load = createWidgetLoad(8000);
      vi.advanceTimersByTime(7999);
      expect(load.state()).toBe('loading');
      vi.advanceTimersByTime(1);
      expect(load.state()).toBe('failed');
      dispose();
    });
  });

  it('keeps a page that got ready in time', () => {
    createRoot((dispose) => {
      const load = createWidgetLoad(8000);
      load.report('ready');
      vi.advanceTimersByTime(10_000);
      expect(load.state()).toBe('ready');
      dispose();
    });
  });

  it('stays failed once the page failed', () => {
    createRoot((dispose) => {
      const load = createWidgetLoad(8000);
      load.report('failed');
      load.report('ready');
      expect(load.state()).toBe('failed');
      dispose();
    });
  });
});
