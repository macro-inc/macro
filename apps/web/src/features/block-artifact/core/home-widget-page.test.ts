import { describe, expect, it } from 'vitest';
import {
  shouldSaveHeight,
  widgetHeight,
  widgetProps,
} from './home-widget-page';

describe('widgetHeight', () => {
  it('reserves the saved height until the page measures itself', () => {
    expect(widgetHeight(undefined, 200, 480)).toBe(200);
    expect(widgetHeight(300, 200, 480)).toBe(300);
  });

  it('caps tall pages at the view’s limit', () => {
    expect(widgetHeight(900, null, 480)).toBe(480);
    expect(widgetHeight(900, null, 240)).toBe(240);
  });

  it('takes the default height when nothing was ever measured', () => {
    expect(widgetHeight(undefined, null, 480)).toBe(320);
    expect(widgetHeight(undefined, null, 240)).toBe(240);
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
