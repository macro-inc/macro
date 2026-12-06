// @vitest-environment jsdom

import { describe, expect, it } from 'vitest';
import { markIdAt } from './commentHover';
import type { MarkStore } from './commentType';

function commentMark() {
  const mark = document.createElement('mark');
  mark.className = 'comment';
  return mark;
}

describe('markIdAt', () => {
  const outer = commentMark();
  const inner = commentMark();
  const textSpan = document.createElement('span');
  inner.append(textSpan);
  outer.append(inner);

  const overlap = commentMark();
  const marks: MarkStore = {
    first: {
      id: 'first',
      markNodes: { outer, overlap },
      existsOnServer: true,
      owner: '',
      isDraft: false,
    },
    second: {
      id: 'second',
      markNodes: { inner, overlap },
      existsOnServer: true,
      owner: '',
      isDraft: false,
    },
  };

  it('ignores a plain element', () => {
    expect(
      markIdAt(document.createElement('span'), marks, () => true)
    ).toBeNull();
  });

  it('resolves a nested text element to its nearest comment mark', () => {
    expect(markIdAt(textSpan, marks, () => true)).toBe('second');
  });

  it('walks to the outer mark when the inner mark has no card', () => {
    expect(markIdAt(textSpan, marks, (id) => id === 'first')).toBe('first');
  });

  it('chooses the mark with a card when two marks share an element', () => {
    expect(markIdAt(overlap, marks, (id) => id === 'second')).toBe('second');
  });

  it('ignores a mark when neither comment in the overlap has a card', () => {
    expect(markIdAt(overlap, marks, () => false)).toBeNull();
  });

  it('ignores a text node event target', () => {
    expect(
      markIdAt(document.createTextNode('Text'), marks, () => true)
    ).toBeNull();
  });
});
