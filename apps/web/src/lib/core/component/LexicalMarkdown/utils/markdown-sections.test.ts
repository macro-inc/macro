// @vitest-environment jsdom
import {
  planBlocks,
  readBlock,
  spanHtml,
} from '@app/features/message-translation/core/blocks';
import { blockBatches } from '@app/features/message-translation/core/segments';
import { htmlTranslationTarget } from '@app/features/message-translation/primitives/html-target';
import { createMarkdownTranslationTarget } from '@app/features/message-translation/primitives/markdown-target';
import { $createLinkNode } from '@lexical/link';
import { StaticRenderNodeTypes } from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import { createRoot } from 'solid-js';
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

describe('keyed translation blocks', () => {
  it('preserves separators when a model trims a split block', () => {
    const block = { key: 'b0', html: '<p k="b0">Bonjour </p>' };
    expect(
      readBlock('<p k="b0">Hello</p>', block)?.map(spanHtml).join('')
    ).toBe('Hello ');
  });
  it('keeps user markup as text and permits inline elements to move for grammar', () => {
    const plan = planBlocks([
      [
        { type: 'text', text: '<b>Bonjour</b> ' },
        {
          type: 'key',
          key: 'link',
          atom: false,
          children: [{ type: 'text', text: 'le monde' }],
        },
      ],
    ]);
    expect(plan.blocks[0].html).toContain('&lt;b&gt;Bonjour&lt;/b&gt;');
    const key = [...plan.origins.keys()][0];
    const spans = readBlock(
      `<p k="b0"><a k="${key}" href="https://invalid.test">the world</a> Hello</p>`,
      plan.blocks[0]
    );
    expect(spans?.map(spanHtml).join('')).toBe(
      `<a k="${key}">the world</a> Hello`
    );
  });

  it('rejects repeated, missing, invented keys and changed link nesting', () => {
    const block = {
      key: 'b0',
      html: '<p k="b0"><a k="l1">Bonjour<span k="a2" translate="no"></span></a></p>',
    };
    expect(
      readBlock('<p k="b0"><a k="l1">Hello</a><span k="a2"></span></p>', block)
    ).toBeUndefined();
    expect(
      readBlock(
        '<p k="b0"><a k="l1">Hello<span k="a2"></span><span k="a2"></span></a></p>',
        block
      )
    ).toBeUndefined();
    expect(
      readBlock('<p k="b0"><a k="l1">Hello</a></p>', block)
    ).toBeUndefined();
    expect(
      readBlock(
        '<p k="b0"><a k="l1">Hello<span k="invented"></span></a></p>',
        block
      )
    ).toBeUndefined();
    expect(
      readBlock(
        '<p k="b0"><a k="l1">Hello<span k="a2">injected</span></a></p>',
        block
      )
    ).toBeUndefined();
  });

  it('strips unknown tags and every model attribute except known keys', () => {
    const block = { key: 'b0', html: '<p k="b0">Bonjour</p>' };
    const spans = readBlock(
      '<p k="b0" onclick="bad()"><b style="display:none">Hello</b><custom> world</custom></p>',
      block
    );
    expect(spans?.map(spanHtml).join('')).toBe('<b>Hello</b> world');
  });

  it('splits balanced inline markup and never cuts a surrogate pair', () => {
    const text = `${'a'.repeat(11950)}𐐀${'b'.repeat(100)}`;
    const plan = planBlocks([
      [{ type: 'format', tag: 'strong', children: [{ type: 'text', text }] }],
    ]);
    expect(plan.blocks).toHaveLength(2);
    const rendered = plan.blocks
      .map((block) => {
        expect(JSON.stringify([block.html]).length).toBeLessThanOrEqual(12_000);
        expect(readBlock(block.html, block)).toBeDefined();
        return new DOMParser().parseFromString(block.html, 'text/html').body
          .textContent;
      })
      .join('');
    expect(rendered).toBe(text);
    expect(rendered).not.toContain('\uFFFD');
  });

  it('budgets JSON escaping and permits more than 64 small blocks', () => {
    const blocks = Array.from(
      { length: 100 },
      (_, index) => `<p k="b${index}">Bonjour</p>`
    );
    expect(blockBatches(blocks)).toEqual([blocks]);
    const large = `<p k="b0">${'"\\\u0000𐐀'.repeat(800)}</p>`;
    const batches = blockBatches([large, large]);
    expect(batches).toHaveLength(2);
    expect(
      batches.every((batch) => JSON.stringify(batch).length <= 12_000)
    ).toBe(true);
    expect(blockBatches([])).toEqual([]);
  });

  it('counts escaped text and balanced tags when splitting a long block', () => {
    const text = '&<Bonjour '.repeat(1800);
    const plan = planBlocks([
      [{ type: 'format', tag: 'b', children: [{ type: 'text', text }] }],
    ]);
    expect(plan.blocks.length).toBeGreaterThan(1);
    for (const block of plan.blocks) {
      expect(JSON.stringify([block.html]).length).toBeLessThanOrEqual(12_000);
      expect(readBlock(block.html, block)).toBeDefined();
    }
    expect(
      plan.blocks
        .map(
          (block) =>
            new DOMParser().parseFromString(block.html, 'text/html').body
              .textContent
        )
        .join('')
    ).toBe(text);
  });

  it('retains attributed inline wrappers and skips only reply-history blockquotes', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p><span style="color:red">Bonjour</span><b class="original">Merci</b></p><blockquote>Encore</blockquote><blockquote type="cite">Quoted</blockquote><div id="divRplyFwdMsg">Header</div><p>History</p>';
    const span = root.querySelector('span');
    const bold = root.querySelector('b');
    const before = root.innerHTML;
    const target = htmlTranslationTarget(root);
    expect(target.blocks).toHaveLength(3);
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'History'
    );
    target.apply(
      target.blocks.map((block) =>
        block.html
          .replace('Bonjour', 'Hello')
          .replace('Merci', 'Thanks')
          .replace('Encore', 'Again')
      )
    );
    expect(root.querySelector('span')).toBe(span);
    expect(root.querySelector('b')).toBe(bold);
    expect(span?.textContent).toBe('Hello');
    expect(bold?.textContent).toBe('Thanks');
    expect(root.querySelector('blockquote')?.textContent).toBe('Again');
    expect(root.querySelector('blockquote[type="cite"]')?.textContent).toBe(
      'Quoted'
    );
    target.restore();
    expect(root.innerHTML).toBe(before);
  });

  it('keeps email layout, original link destinations and excluded content intact', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<table><tbody><tr><td><p>Bonjour <a href="https://example.com">monde</a><br>suite</p><p>Merci</p><div class="gmail_signature">Signature</div><div class="gmail_quote">Quoted</div></td></tr></tbody></table>';
    document.body.append(root);
    const before = root.innerHTML;
    const target = htmlTranslationTarget(root);
    expect(target.blocks).toHaveLength(2);
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'https://example.com'
    );
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'Signature'
    );
    expect(target.exclusions['email-signature'].skip).toBe(1);
    expect(target.exclusions['quoted-history'].skip).toBe(1);
    const replies = target.blocks.map((block) =>
      block.html
        .replace('Bonjour', 'Hello')
        .replace('monde', 'world')
        .replace('Merci', 'Thanks')
    );
    expect(target.apply(replies)).toBe(0);
    expect(root.querySelector('table')).not.toBeNull();
    expect(root.querySelector('a')?.getAttribute('href')).toBe(
      'https://example.com'
    );
    expect(root.querySelector('a')?.textContent).toBe('world');
    expect(root.querySelector('br')).not.toBeNull();
    target.restore();
    expect(root.innerHTML).toBe(before);
    root.remove();
  });

  it('keeps a failed email block original while applying a valid neighbour', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p>Bonjour</p><p>Merci</p>';
    const target = htmlTranslationTarget(root);
    expect(target.apply(['<p k="wrong">Bad</p>', '<p k="b1">Thanks</p>'])).toBe(
      1
    );
    expect(root.textContent).toBe('BonjourThanks');
    target.restore();
    expect(root.textContent).toBe('BonjourMerci');
  });

  it('rebuilds a separate Lexical state with original links and inline code', () => {
    const editor = createEditor({
      nodes: StaticRenderNodeTypes,
      onError: (error) => {
        throw error;
      },
    });
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append(
            $createTextNode('Bonjour '),
            $createLinkNode('https://example.com').append(
              $createTextNode('monde')
            ),
            $createTextNode(' x < y').toggleFormat('code')
          )
        );
      },
      { discrete: true }
    );
    const original = JSON.stringify(editor.getEditorState().toJSON());
    createRoot((dispose) => {
      const source = createMarkdownTranslationTarget(() =>
        editor.getEditorState()
      );
      const target = source.target()!;
      expect(target.exclusions['inline-code'].atom).toBe(1);
      expect(
        target.apply(
          target.blocks.map((block) =>
            block.html.replace('Bonjour', 'Hello').replace('monde', 'world')
          )
        )
      ).toBe(0);
      const translated = source.translatedState()!;
      expect(translated).toContain('Hello');
      expect(translated).toContain('https://example.com');
      expect(translated).toContain('x < y');
      expect(JSON.stringify(editor.getEditorState().toJSON())).toBe(original);
      target.restore();
      expect(source.translatedState()).toBeUndefined();
      dispose();
    });
  });
  it('leaves raw text after Outlook headers outside the request', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p>Bonjour</p><div id="divRplyFwdMsg">Header</div>Quoted text';
    const target = htmlTranslationTarget(root);
    expect(target.blocks).toHaveLength(1);
    expect(target.blocks[0].html).not.toContain('Quoted');
    target.apply([target.blocks[0].html.replace('Bonjour', 'Hello')]);
    expect(root.textContent).toBe('HelloHeaderQuoted text');
  });

  it('retains an empty named link beside translated text', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p><a id="section" href="#section"></a>Bonjour</p>';
    const before = root.innerHTML;
    const target = htmlTranslationTarget(root);
    expect(target.blocks[0].html).toContain('<a k=');
    expect(
      target.apply([target.blocks[0].html.replace('Bonjour', 'Hello')])
    ).toBe(0);
    expect(root.querySelector('a')?.getAttribute('id')).toBe('section');
    target.restore();
    expect(root.innerHTML).toBe(before);
  });
  it('leaves text after a signature delimiter between breaks untranslated', () => {
    const root = document.createElement('div');
    root.innerHTML = '<div>Bonjour<br>-- <br>Signature</div>';
    const original = root.innerHTML;
    const target = htmlTranslationTarget(root);
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'Signature'
    );
    target.apply(
      target.blocks.map((block) => block.html.replace('Bonjour', 'Hello'))
    );
    expect(root.textContent).toBe('Hello-- Signature');
    target.restore();
    expect(root.innerHTML).toBe(original);
  });
});
