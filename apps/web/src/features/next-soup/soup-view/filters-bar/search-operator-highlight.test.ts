import { describe, expect, it } from 'vitest';
import { operatorRanges } from './search-operator-highlight';

function field(html: string) {
  const root = document.createElement('div');
  root.setAttribute('contenteditable', 'true');
  root.innerHTML = html;
  return root;
}

describe('operatorRanges', () => {
  it('covers each typed operator across the field’s text nodes', () => {
    const root = field(
      '<p><span>launch type:</span><span>task </span><span contenteditable="false">Ana Lima</span><span> tag:finance</span></p>'
    );

    expect(operatorRanges(root).map((range) => range.toString())).toEqual([
      'type:task',
      'tag:finance',
    ]);
  });

  it('marks the organizer an event search names', () => {
    const marked = (html: string) =>
      operatorRanges(field(html)).map((range) => range.toString());

    expect(marked('<p><span>type:calendar from:me</span></p>')).toEqual([
      'type:calendar',
      'from:me',
    ]);
    expect(marked('<p><span>author:me type:event</span></p>')).toEqual([
      'author:me',
      'type:event',
    ]);
  });

  it('never runs an operator into a mention pill', () => {
    const root = field(
      '<p><span>tag:fin</span><span contenteditable="false">ance</span></p>'
    );

    expect(operatorRanges(root).map((range) => range.toString())).toEqual([
      'tag:fin',
    ]);
  });
});
