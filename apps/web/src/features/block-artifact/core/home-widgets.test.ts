import { describe, expect, it } from 'vitest';
import {
  DESKTOP_WIDGET_MAX_HEIGHT,
  moveWidget,
  shouldSaveHeight,
  TOUCH_WIDGET_MAX_HEIGHT,
  widgetHeight,
  widgetProps,
} from './home-widgets';

describe('widgetHeight', () => {
  it('reserves the saved height until the page measures itself', () => {
    expect(widgetHeight(undefined, 200, DESKTOP_WIDGET_MAX_HEIGHT)).toBe(200);
    expect(widgetHeight(300, 200, DESKTOP_WIDGET_MAX_HEIGHT)).toBe(300);
  });

  it('caps tall pages lower on touch than on desktop', () => {
    expect(widgetHeight(900, null, DESKTOP_WIDGET_MAX_HEIGHT)).toBe(480);
    expect(widgetHeight(900, null, TOUCH_WIDGET_MAX_HEIGHT)).toBe(240);
  });

  it('takes the default height when nothing was ever measured', () => {
    expect(widgetHeight(undefined, null, DESKTOP_WIDGET_MAX_HEIGHT)).toBe(320);
    expect(widgetHeight(undefined, null, TOUCH_WIDGET_MAX_HEIGHT)).toBe(240);
  });
});

describe('shouldSaveHeight', () => {
  it('saves a first measurement and a real change, not a jitter', () => {
    expect(shouldSaveHeight(null, 212.4)).toBe(true);
    expect(shouldSaveHeight(213, 215)).toBe(false);
    expect(shouldSaveHeight(213, 260)).toBe(true);
  });

  it('ignores a page that reports no content yet', () => {
    expect(shouldSaveHeight(null, 0)).toBe(false);
    expect(shouldSaveHeight(null, Number.NaN)).toBe(false);
  });
});

describe('moveWidget', () => {
  it('moves a widget one place up or down', () => {
    expect(moveWidget(['a', 'b', 'c'], 'c', -1)).toEqual(['a', 'c', 'b']);
    expect(moveWidget(['a', 'b', 'c'], 'a', 1)).toEqual(['b', 'a', 'c']);
  });

  it('refuses to move past either end or a widget not on Home', () => {
    expect(moveWidget(['a', 'b'], 'a', -1)).toBeUndefined();
    expect(moveWidget(['a', 'b'], 'b', 1)).toBeUndefined();
    expect(moveWidget(['a', 'b'], 'z', 1)).toBeUndefined();
  });
});

describe('widgetProps', () => {
  it('keeps text, numbers and booleans and drops anything else', () => {
    expect(
      widgetProps({
        project: 'p1',
        days: 7,
        compact: true,
        items: [1],
        gone: null,
      })
    ).toEqual({ project: 'p1', days: 7, compact: true });
    expect(widgetProps(undefined)).toEqual({});
  });
});
