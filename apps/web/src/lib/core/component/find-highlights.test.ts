import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import {
  createFindHighlights,
  findTextPattern,
  findTextRanges,
  textMatches,
} from './find-highlights';

afterEach(() => {
  document.body.innerHTML = '';
});

describe('findTextPattern', () => {
  it('matches word starts, case-insensitively, across any spacing', () => {
    const pattern = findTextPattern('  Launch   plan ');
    expect(pattern).toBeDefined();
    if (!pattern) return;
    expect(textMatches('the launch\nPlanning doc', pattern)).toBe(true);
    expect(textMatches('relaunch plan', pattern)).toBe(false);
  });

  it('treats typed punctuation literally', () => {
    const pattern = findTextPattern('a.b (c)');
    expect(pattern && textMatches('see a.b (c) here', pattern)).toBe(true);
    expect(pattern && textMatches('see axb (c) here', pattern)).toBe(false);
  });

  it('is undefined with nothing to find', () => {
    expect(findTextPattern('   ')).toBeUndefined();
  });
});

describe('findTextRanges', () => {
  it('finds matches that span formatted text nodes', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p>Ship the <strong>bud</strong>get today</p>';
    const pattern = findTextPattern('budget');
    if (!pattern) throw new Error('no pattern');
    const ranges = findTextRanges(root, pattern);
    expect(ranges.map((range) => range.toString())).toEqual(['budget']);
  });

  it('never joins text across paragraphs into one phrase', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p>the end</p><p>start here</p>';
    const pattern = findTextPattern('end start');
    if (!pattern) throw new Error('no pattern');
    expect(findTextRanges(root, pattern)).toEqual([]);
  });
});

describe('createFindHighlights', () => {
  it('reads the rendered messages without changing their DOM', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<div data-message-id="a"><div data-message-content><p>budget plan</p></div></div>' +
      '<div data-message-id="b"><div data-message-content><p>other budget</p></div></div>';
    document.body.append(root);
    const before = root.innerHTML;
    const seen: string[] = [];
    const [words, setWords] = createSignal('budget');
    const dispose = createRoot((dispose) => {
      createFindHighlights({
        root: () => root,
        pattern: () => findTextPattern(words()),
        targets: function* (element) {
          for (const content of element.querySelectorAll(
            '[data-message-content]'
          )) {
            const key =
              content
                .closest('[data-message-id]')
                ?.getAttribute('data-message-id') ?? '';
            seen.push(key);
            yield { key, element: content };
          }
        },
        activeKey: () => 'b',
      });
      return dispose;
    });
    setWords('plan');
    dispose();
    expect(seen).toContain('a');
    expect(seen).toContain('b');
    expect(root.innerHTML).toBe(before);
  });
});
