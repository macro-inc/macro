import { describe, expect, it } from 'vitest';
import { BROWSER_RESERVED, nextCase, pptxShortcuts } from './shortcuts';

describe('the shortcut table', () => {
  for (const mac of [true, false]) {
    const table = pptxShortcuts(mac);
    it(`binds nothing the browser keeps (${mac ? 'Mac' : 'Windows'})`, () => {
      const bound = table.flatMap((s) => s.keys);
      expect(bound.filter((key) => BROWSER_RESERVED.includes(key))).toEqual([]);
    });
    it(`names each shortcut once (${mac ? 'Mac' : 'Windows'})`, () => {
      const ids = table.map((s) => s.id);
      expect(new Set(ids).size).toBe(ids.length);
    });
    it(`shares a key only between shortcuts for different selections (${mac ? 'Mac' : 'Windows'})`, () => {
      const byKey = new Map<string, string[]>();
      for (const s of table)
        for (const key of s.keys)
          byKey.set(key, [...(byKey.get(key) ?? []), s.id]);
      const shared = [...byKey.entries()]
        .filter(([, ids]) => ids.length > 1)
        .map(([key, ids]) => `${key}: ${ids.join(', ')}`)
        .sort();
      // Each pair splits by context: a slide with nothing selected, or
      // selected shapes and text.
      expect(shared).toEqual([
        'cmd+=: zoomIn, subscript',
        'cmd+arrowdown: moveSlideDown, nudgeDown',
        'cmd+arrowup: moveSlideUp, nudgeUp',
        'shift+cmd+=: zoomIn, superscript',
        'shift+cmd+arrowdown: moveSlideToEnd, nudgeFarDown',
        'shift+cmd+arrowup: moveSlideToStart, nudgeFarUp',
      ]);
    });
  }
  it('clears formatting with Control+Space on a Mac, where Cmd+Space is Spotlight', () => {
    const clear = (mac: boolean) =>
      pptxShortcuts(mac).find((s) => s.id === 'clearFormatting')?.keys;
    expect(clear(true)).toEqual(['ctrl+space']);
    expect(clear(false)).toEqual(['cmd+space']);
  });
});

describe('change case', () => {
  it('cycles lowercase, UPPERCASE, Sentence case', () => {
    expect(nextCase('Hello World')).toBe('hello world');
    expect(nextCase('hello world')).toBe('HELLO WORLD');
    expect(nextCase('HELLO WORLD. AGAIN')).toBe('Hello world. Again');
  });
  it('leaves text without letters alone', () => {
    expect(nextCase('42 – 7')).toBe('42 – 7');
  });
});
