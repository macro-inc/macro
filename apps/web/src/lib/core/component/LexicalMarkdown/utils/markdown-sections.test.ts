// @vitest-environment jsdom

import type { TranslationTarget } from '@app/features/message-translation/core/translation';
import { cleanTranslationHtml } from '@app/features/message-translation/core/translation-html';
import { createTranslation } from '@app/features/message-translation/primitives/create-translation';
import { htmlTranslationTarget } from '@app/features/message-translation/primitives/html-target';
import {
  messageTranslationTarget,
  prepareMessageTranslation,
} from '@app/features/message-translation/primitives/translation-editor';
import {
  blockBatches,
  translationBlocks,
} from '@app/features/message-translation/queries/translate-segments';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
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
  it('cleans markup without duplicating the server key validator', () => {
    const clean = cleanTranslationHtml(
      '<p k="b0"><b style="color:red">Hello</b><a k="link" href="https://invalid.test">world</a><custom>!</custom></p>'
    );
    expect(clean.body.innerHTML).toBe('<b>Hello</b><a k="link">world</a>!');
  });

  it('uses DOM ranges to split balanced markup without splitting surrogate pairs', () => {
    const content = document.createElement('p');
    const text = `${'a'.repeat(11950)}𐐀${'b'.repeat(100)}`;
    const bold = document.createElement('strong');
    bold.textContent = text;
    content.append(bold);
    const blocks = translationBlocks(content, 'b0');
    expect(blocks).toHaveLength(2);
    expect(
      blocks
        .map((block) => cleanTranslationHtml(block.html).body.textContent)
        .join('')
    ).toBe(text);
    for (const block of blocks) {
      expect(JSON.stringify([block.html]).length).toBeLessThanOrEqual(12_000);
      expect(block.html).not.toContain('\uFFFD');
    }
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
    const content = document.createElement('p');
    const bold = document.createElement('b');
    const text = '&<Bonjour '.repeat(1800);
    bold.textContent = text;
    content.append(bold);
    const blocks = translationBlocks(content, 'b0');
    expect(blocks.length).toBeGreaterThan(1);
    for (const block of blocks)
      expect(JSON.stringify([block.html]).length).toBeLessThanOrEqual(12_000);
    expect(
      blocks
        .map((block) => cleanTranslationHtml(block.html).body.textContent)
        .join('')
    ).toBe(text);
  });

  it('retains attributed inline wrappers and skips only reply-history blockquotes', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p><span style="color:red">Bonjour</span><b class="original">Merci</b></p><blockquote>Encore</blockquote><blockquote type="cite">Quoted</blockquote><div id="divRplyFwdMsg">Header</div><p>History</p>';
    const before = root.innerHTML;
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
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
    expect(root.querySelector('span')?.getAttribute('style')).toBe('color:red');
    expect(root.querySelector('b')?.getAttribute('class')).toBe('original');
    expect(root.querySelector('span')?.textContent).toBe('Hello');
    expect(root.querySelector('b')?.textContent).toBe('Thanks');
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
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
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
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
    expect(target.apply([null, '<p k="b1">Thanks</p>'])).toBe(1);
    expect(root.textContent).toBe('BonjourThanks');
    target.restore();
    expect(root.textContent).toBe('BonjourMerci');
  });

  it('rebuilds a separate Lexical state with original links and inline code', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      'Bonjour [monde](https://example.com) `x < y`',
      (value) => {
        state = value;
      }
    );
    expect(target.exclusions['inline-code'].atom).toBe(1);
    expect(
      target.apply(
        target.blocks.map((block) =>
          block.html.replace('Bonjour', 'Hello').replace('monde', 'world')
        )
      )
    ).toBe(0);
    expect(state).toContain('Hello');
    expect(state).toContain('https://example.com');
    expect(state).toContain('x < y');
    target.restore();
    expect(state).toBeUndefined();
  });
  it('leaves raw text after Outlook headers outside the request', () => {
    const root = document.createElement('div');
    root.innerHTML =
      '<p>Bonjour</p><div id="divRplyFwdMsg">Header</div>Quoted text';
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
    expect(target.blocks).toHaveLength(1);
    expect(target.blocks[0].html).not.toContain('Quoted');
    target.apply([target.blocks[0].html.replace('Bonjour', 'Hello')]);
    expect(root.textContent).toBe('HelloHeaderQuoted text');
  });

  it('retains an empty named link beside translated text', () => {
    const root = document.createElement('div');
    root.innerHTML = '<p><a id="section" href="#section"></a>Bonjour</p>';
    const before = root.innerHTML;
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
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
    const inputHtml = root.innerHTML;
    const target = htmlTranslationTarget(inputHtml, (html) => {
      root.innerHTML = html ?? inputHtml;
    });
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
  it('retains list, heading, table and code structure while replacing their text', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      '# Bonjour\n\n- Merci\n  - Encore\n\n| Salut | Monde |\n| --- | --- |\n| Texte | Francais |\n\n```js\nconst original = true;\n```',
      (value) => {
        state = value;
      }
    );
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'const original'
    );
    target.apply(target.blocks.map((block) => block.html));
    const original = JSON.parse(state!);
    target.apply(
      target.blocks.map((block) =>
        block.html
          .replaceAll('Bonjour', 'Hello')
          .replaceAll('Merci', 'Thanks')
          .replaceAll('Encore', 'Again')
          .replaceAll('Salut', 'Hi')
      )
    );
    const translated = JSON.parse(state!);
    const types = (node: {
      type: string;
      children?: { type: string }[];
    }): string[] => [node.type, ...(node.children ?? []).flatMap(types)];
    expect(types(translated.root)).toEqual(types(original.root));
    expect(state).toContain('Hello');
    expect(state).toContain('Thanks');
    expect(state).toContain('Again');
    expect(state).toContain('const original = true;');
  });

  it('leaves a null-marked message block exactly original without discarding its neighbour', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      'Bonjour\n\nMerci **beaucoup**',
      (value) => {
        state = value;
      }
    );
    expect(target.blocks).toHaveLength(2);
    target.apply([null, target.blocks[1].html.replace('Merci', 'Thanks')]);
    expect(state).toContain('Bonjour');
    expect(state).toContain('Thanks');
    expect(state).toContain('beaucoup');
  });
  it('splits atom-only prefixes without sending them or losing their nodes', () => {
    const html = `<p>${'<br>'.repeat(600)}Bonjour</p>`;
    let result: string | undefined;
    const target = htmlTranslationTarget(html, (value) => {
      result = value;
    });
    expect(target.blocks).toHaveLength(1);
    expect(
      JSON.stringify(target.blocks.map((block) => block.html)).length
    ).toBeLessThanOrEqual(12_000);
    target.apply(
      target.blocks.map((block) => block.html.replace('Bonjour', 'Hello'))
    );
    const document = new DOMParser().parseFromString(result!, 'text/html');
    expect(document.querySelectorAll('br')).toHaveLength(600);
    expect(document.body.textContent).toBe('Hello');
  });

  it('makes split link keys unique and retains their original destination', () => {
    let result: string | undefined;
    const target = messageTranslationTarget(
      `[${'Bonjour '.repeat(2500)}](https://example.com)`,
      (value) => {
        result = value;
      }
    );
    expect(target.blocks.length).toBeGreaterThan(1);
    const keys = target.blocks.flatMap((block) =>
      [
        ...new DOMParser()
          .parseFromString(block.html, 'text/html')
          .querySelectorAll('[k]'),
      ].map((element) => element.getAttribute('k'))
    );
    expect(new Set(keys).size).toBe(keys.length);
    target.apply(target.blocks.map((block) => block.html));
    expect(result).toContain('https://example.com');
    expect((result?.match(/Bonjour/g) ?? []).length).toBe(2500);
  });

  it('lazily discovers an excluded-only message without a request or error', async () => {
    let prepared = 0;
    let requests = 0;
    let errors = 0;
    const { translation, dispose } = createRoot((dispose) => ({
      dispose,
      translation: createTranslation({
        language: () => 'en',
        scope: () => 'test',
        content: () => '```js\nconst value = 1;\n```',
        sourceLanguage: () => 'fr',
        surface: 'channel',
        message: () => ({ type: 'channel', id: 'id' }),
        target: () => undefined,
        prepare: () => {
          prepared++;
          return messageTranslationTarget(
            '```js\nconst value = 1;\n```',
            () => {}
          );
        },
        translate: async () => {
          requests++;
          return ok([]);
        },
        onError: () => {
          errors++;
        },
      }),
    }));
    expect(prepared).toBe(0);
    await translation.toggle();
    expect(prepared).toBe(1);
    expect(requests).toBe(0);
    expect(errors).toBe(0);
    expect(translation.visible()).toBe(false);
    dispose();
  });
  it('keeps resolved citations as original atoms instead of translating citation tokens', async () => {
    let state: string | undefined;
    const source =
      'Bonjour [[document-mention;00000000-0000-4000-8000-000000000001]] monde';
    const resolved =
      'Bonjour <m-document-mention>{"documentId":"00000000-0000-4000-8000-000000000001","blockName":"md","documentName":"Cited document","blockParams":{}}</m-document-mention> monde';
    const target = await prepareMessageTranslation(
      source,
      (value) => {
        state = value;
      },
      async (input) => {
        expect(input).toBe(source);
        return resolved;
      }
    );
    expect(target.exclusions.mention.atom).toBe(1);
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'document-mention'
    );
    expect(target.blocks.map((block) => block.html).join('')).not.toContain(
      'Cited document'
    );
    target.apply(
      target.blocks.map((block) => block.html.replace('Bonjour', 'Hello'))
    );
    expect(state).toContain('Hello');
    expect(state).toContain('00000000-0000-4000-8000-000000000001');
    expect(state).toContain('Cited document');
    expect(state).not.toContain('[[document-mention;');
  });

  it('ignores a target prepared for a replaced message', async () => {
    let resolve!: (target: TranslationTarget) => void;
    const prepared = new Promise<TranslationTarget>((ready) => {
      resolve = ready;
    });
    let requests = 0;
    let changes = 0;
    const { translation, setContent, dispose } = createRoot((dispose) => {
      const [content, setContent] = createSignal('Bonjour');
      return {
        dispose,
        setContent,
        translation: createTranslation({
          language: () => 'en',
          scope: () => 'test',
          content,
          sourceLanguage: () => 'fr',
          surface: 'channel',
          message: () => ({ type: 'channel', id: 'id' }),
          target: () => undefined,
          prepare: () => prepared,
          translate: async () => {
            requests++;
            return ok([]);
          },
          onError: () => {
            changes++;
          },
        }),
      };
    });
    const pending = translation.toggle();
    expect(translation.pending()).toBe(true);
    setContent('Replacement');
    expect(translation.pending()).toBe(false);
    resolve({
      blocks: [{ key: 'b0', html: '<p k="b0">Bonjour</p>' }],
      exclusions: {},
      apply: () => {
        changes++;
        return 0;
      },
      restore: () => {
        changes++;
      },
    });
    await pending;
    expect(requests).toBe(0);
    expect(changes).toBe(0);
    dispose();
  });
});
