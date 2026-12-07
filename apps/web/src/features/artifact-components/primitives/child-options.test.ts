import { describe, expect, it } from 'vitest';
import { optionSections, readOptions } from './child-options';

function children(html: string): Node[] {
  const holder = document.createElement('div');
  holder.innerHTML = html;
  return [...holder.childNodes];
}

describe('readOptions', () => {
  it('reads options, groups and separators, skipping other nodes', () => {
    const entries = readOptions(
      children(
        'text<option value="a">A</option><option value="b" disabled label="Bee"></option><hr><optgroup label="More"><option value="c">C</option></optgroup><p>x</p>'
      )
    );
    expect(entries).toEqual([
      { kind: 'option', value: 'a', label: 'A', disabled: false },
      { kind: 'option', value: 'b', label: 'Bee', disabled: true },
      { kind: 'separator' },
      {
        kind: 'group',
        label: 'More',
        options: [{ kind: 'option', value: 'c', label: 'C', disabled: false }],
      },
    ]);
  });
});

describe('optionSections', () => {
  it('splits options into sections at separators and groups', () => {
    const sections = optionSections(
      readOptions(
        children(
          '<option value="a">A</option><hr><option value="b">B</option><optgroup label="G"><option value="c">C</option></optgroup><hr><hr>'
        )
      )
    );
    expect(
      sections.map((section) => ({
        label: section.label,
        values: section.options.map((option) => option.value),
      }))
    ).toEqual([
      { label: undefined, values: ['a'] },
      { label: undefined, values: ['b'] },
      { label: 'G', values: ['c'] },
    ]);
  });
});
