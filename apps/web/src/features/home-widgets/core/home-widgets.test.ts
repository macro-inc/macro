import { describe, expect, it } from 'vitest';
import { moveWidget, widgetView } from './home-widgets';

describe('widgetView', () => {
  it('shows each kind of item its own way', () => {
    expect(widgetView({ itemType: 'database' })).toBe('database');
    expect(widgetView({ itemType: 'document', fileType: 'artifact' })).toBe(
      'artifact'
    );
    expect(widgetView({ itemType: 'document', fileType: 'md' })).toBe('editor');
    expect(widgetView({ itemType: 'document', fileType: 'canvas' })).toBe(
      'editor'
    );
    expect(widgetView({ itemType: 'document', fileType: 'pdf' })).toBe('card');
    expect(widgetView({ itemType: 'document', fileType: null })).toBe('card');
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
