import { describe, expect, it } from 'vitest';
import { splitMarkdownSections } from './markdown-sections';

describe('splitMarkdownSections', () => {
  it('keeps text without headings or fences whole', () => {
    expect(splitMarkdownSections('one\n\ntwo\n- a\n- b')).toEqual([
      'one\n\ntwo\n- a\n- b',
    ]);
  });

  it('cuts before top-level headings and code fences after a blank line', () => {
    const markdown = [
      'Intro.',
      '',
      '## Design',
      'Text.',
      '',
      '```rust',
      'fn main() {}',
      '```',
      '',
      'After.',
    ].join('\n');
    expect(splitMarkdownSections(markdown)).toEqual([
      'Intro.\n',
      '## Design\nText.\n',
      '```rust\nfn main() {}\n```\n\nAfter.',
    ]);
  });

  it('rejoins to the original text', () => {
    const markdown = '# A\n\n## B\n\n```\nx\n```\n\n# C\n';
    expect(splitMarkdownSections(markdown).join('\n')).toBe(markdown);
  });

  it('never cuts inside a code fence, even at a heading', () => {
    const markdown = '```md\n\n# not a heading\n\n```\n\n# Heading';
    expect(splitMarkdownSections(markdown)).toEqual([
      '```md\n\n# not a heading\n\n```\n',
      '# Heading',
    ]);
  });

  it('only closes a fence with the same marker, at least as long', () => {
    const markdown = '````\n```\n\n# inside\n````\n\n# Outside';
    expect(splitMarkdownSections(markdown)).toEqual([
      '````\n```\n\n# inside\n````\n',
      '# Outside',
    ]);
  });

  it('keeps an unclosed fence, as while it streams, in one section', () => {
    expect(
      splitMarkdownSections('Text.\n\n```ts\nconst a = 1;\n\n# x')
    ).toEqual(['Text.\n', '```ts\nconst a = 1;\n\n# x']);
  });

  it('does not cut where a heading continues a block without a blank line', () => {
    expect(splitMarkdownSections('- item\n# Heading')).toEqual([
      '- item\n# Heading',
    ]);
  });

  it('never cuts inside display math or a raw HTML block', () => {
    expect(splitMarkdownSections('$$\n\n# x\n$$\n\n# After')).toEqual([
      '$$\n\n# x\n$$\n',
      '# After',
    ]);
    expect(splitMarkdownSections('<!--\n\n# x\n-->\n\n# After')).toEqual([
      '<!--\n\n# x\n-->\n',
      '# After',
    ]);
  });

  it('leaves indented headings to the block they belong to', () => {
    expect(splitMarkdownSections('- item\n\n  # nested')).toEqual([
      '- item\n\n  # nested',
    ]);
  });
  it('never cuts inside a block Lexical reads across lines', () => {
    const blocks = [
      '<details><summary>Build output</summary>\n\n```\nerror\n```\n\n</details>',
      '<details>\n<summary>More</summary>\n\n## Inside\n\ntext\n</details>',
      '<blockquote>\n\n## H\n\ntext\n</blockquote>',
      '<system_notification>\n\n# Event\n\ndetail\n</system_notification>',
      '- item\n\n    ```bash\n    x\n\n```\n\nafter',
    ];
    for (const block of blocks) {
      expect(splitMarkdownSections(`Intro.\n\n${block}\n\n## After`)).toEqual([
        `Intro.\n\n${block}\n`,
        '## After',
      ]);
    }
  });

  it('tracks one-line fences as Lexical does', () => {
    expect(
      splitMarkdownSections('```npm i```\n\n```py\nx\n\n# c\n```\n\n# H')
    ).toEqual(['```npm i```\n', '```py\nx\n\n# c\n```\n', '# H']);
  });

  it('never makes a section of blank lines alone', () => {
    expect(splitMarkdownSections('\n## Plan\n\nText.')).toEqual([
      '\n## Plan\n\nText.',
    ]);
    expect(splitMarkdownSections('\n\n```ts\nx\n```')).toEqual([
      '\n\n```ts\nx\n```',
    ]);
  });
});
