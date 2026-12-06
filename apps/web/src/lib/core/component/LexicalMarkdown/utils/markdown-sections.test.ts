// @vitest-environment jsdom

import {
  detectLanguage,
  shouldOfferTranslation,
} from '@app/features/message-translation/core/detect-language';
import type { TranslationTarget } from '@app/features/message-translation/core/translation';
import { normalizedHtml } from '@app/features/message-translation/core/translation-html';
import { createTranslation } from '@app/features/message-translation/primitives/create-translation';
import { htmlTranslationTarget } from '@app/features/message-translation/primitives/html-target';
import {
  messageTranslationTarget,
  prepareMessageTranslation,
} from '@app/features/message-translation/primitives/translation-editor';
import { blockBatches } from '@app/features/message-translation/queries/translate-segments';
import { ok } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { splitMarkdownSections } from './markdown-sections';

const FRENCH =
  "Bonjour à tous, je voulais vous remercier pour votre aide pendant la réunion d'hier.";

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
  function emailTarget(html: string) {
    const output: { html?: string } = {};
    const target = htmlTranslationTarget(html, (value) => {
      output.html = value;
    });
    const rendered = () =>
      new DOMParser().parseFromString(output.html ?? html, 'text/html').body;
    return { target, output, rendered };
  }

  it('normalizes to text, formatting tags and keyed placeholders and links only', () => {
    const parsed = new DOMParser().parseFromString(
      '<p class="x"><strong style="color:red"><b>Hello</b></strong> <a k="7" href="https://invalid.test" onclick="x()">wo<em>rld</em></a><span k="3" translate="no">kept?</span><span>plain</span><del>old</del><b k="9">bold</b><script>bad()</script><custom>!</custom></p>',
      'text/html'
    );
    expect(normalizedHtml(parsed.body)).toBe(
      '<strong><b>Hello</b></strong> <a k="7">wo<em>rld</em></a><span k="3"></span>plain<del>old</del><b>bold</b>!'
    );
  });

  it('fills batches to the JSON budget and sends an oversized block alone', () => {
    const blocks = Array.from({ length: 100 }, () => 'Bonjour');
    expect(blockBatches(blocks)).toEqual([blocks]);
    const large = '"\\\u0000𐐀'.repeat(4000);
    expect(blockBatches(['a', large, 'b'])).toEqual([['a'], [large], ['b']]);
    expect(blockBatches([])).toEqual([]);
  });

  it('offers a different language or script, never unknown or related languages', () => {
    expect(shouldOfferTranslation('fr', 'en')).toBe(true);
    expect(shouldOfferTranslation('en', 'en-GB')).toBe(false);
    // eld names no script, so Chinese never looks like the other script.
    expect(shouldOfferTranslation('zh', 'zh-Hant')).toBe(false);
    expect(shouldOfferTranslation('zh-Hant', 'zh-Hans')).toBe(true);
    expect(shouldOfferTranslation(undefined, 'en')).toBe(false);
    expect(shouldOfferTranslation('not a tag', 'en')).toBe(false);
    expect(shouldOfferTranslation('no', 'da')).toBe(false);
    expect(shouldOfferTranslation('id', 'ms')).toBe(false);
    expect(shouldOfferTranslation('sk', 'cs')).toBe(false);
  });

  it('detects prose of at least ten letters, ignoring code, mentions and links', async () => {
    const { eld } = await import('eld/extrasmall');
    expect(detectLanguage(eld, FRENCH)).toBe('fr');
    expect(detectLanguage(eld, 'Bonjour')).toBeUndefined();
    const quoted = `${FRENCH}\n\n> ${'Thanks for the update, see you at the meeting tomorrow. '.repeat(4)}\n-- \nBest regards from the whole team`;
    expect(detectLanguage(eld, quoted)).toBe('fr');
    expect(
      detectLanguage(
        eld,
        'Merci https://example.com/une-tres-longue-adresse `const valeur = un;`'
      )
    ).toBeUndefined();
  });

  it('keeps email layout, attributed wrappers, link destinations and exclusions', () => {
    const { target, rendered } = emailTarget(
      '<table><tbody><tr><td><p>Bonjour <a href="https://example.com">monde</a><br>suite <span style="color:red">rouge</span></p><p>Merci</p><div class="gmail_signature">Signature</div><div class="gmail_quote">Quoted</div></td></tr></tbody></table>'
    );
    expect(target.blocks).toEqual([
      'Bonjour <a k="0">monde</a><span k="1"></span>suite <a k="2">rouge</a>',
      'Merci',
    ]);
    expect(target.exclusions['email-signature'].skip).toBe(1);
    expect(target.exclusions['quoted-history'].skip).toBe(1);
    target.apply([
      'Hello <a k="0">world</a><span k="1"></span>next <a k="2">red</a>',
      'Thanks',
    ]);
    const body = rendered();
    expect(body.querySelector('table')).not.toBeNull();
    expect(body.querySelector('a')?.getAttribute('href')).toBe(
      'https://example.com'
    );
    expect(body.querySelector('a')?.textContent).toBe('world');
    expect(body.querySelector('span[style]')?.textContent).toBe('red');
    expect(body.querySelector('br')).not.toBeNull();
    expect(body.textContent).toBe('Hello worldnext redThanksSignatureQuoted');
  });

  it('wraps loose email text beside blocks and keeps a failed block original', () => {
    const { target, rendered } = emailTarget(
      '<div dir="ltr">Bonjour,<div><br></div><div>Merci</div></div>'
    );
    expect(target.blocks).toEqual(['Bonjour,', 'Merci']);
    target.apply(['Hello,', null]);
    expect(rendered().textContent).toBe('Hello,Merci');
    target.apply(['Hello,', 'Thanks']);
    expect(rendered().textContent).toBe('Hello,Thanks');
    target.apply(['Hello,', null]);
    expect(rendered().textContent).toBe('Hello,Merci');
  });

  it('keys a link around a styled span once and never nests keyed wrappers', () => {
    const { target, rendered } = emailTarget(
      '<p>Voir <a href="https://example.com"><span style="color:blue">ici</span></a> merci</p><p><span style="color:red">Va <a href="https://example.org">là</a></span></p>'
    );
    expect(target.blocks).toEqual([
      'Voir <a k="0">ici</a> merci',
      'Va <a k="1">là</a>',
    ]);
    target.apply(['See <a k="0">here</a> thanks', null]);
    const link = rendered().querySelector('a');
    expect(link?.getAttribute('href')).toBe('https://example.com');
    expect(link?.querySelector('span[style]')?.textContent).toBe('here');
    expect(rendered().textContent).toBe('See here thanksVa là');
    expect(rendered().querySelector('span[style] a')?.textContent).toBe('là');
  });

  it('leaves Outlook history, signature delimiters and empty anchors original', () => {
    const outlook = emailTarget(
      '<p>Bonjour</p><div id="divRplyFwdMsg">Header</div><p>History</p>'
    );
    expect(outlook.target.blocks).toEqual(['Bonjour']);

    const signature = emailTarget('<div>Bonjour<br>-- <br>Signature</div>');
    expect(signature.target.blocks).toEqual(['Bonjour<span k="0"></span>']);
    signature.target.apply(['Hello<span k="0"></span>']);
    expect(signature.rendered().textContent).toBe('Hello-- Signature');

    const anchor = emailTarget(
      '<p><a id="section" href="#section"></a>Bonjour</p>'
    );
    anchor.target.apply([anchor.target.blocks[0].replace('Bonjour', 'Hello')]);
    expect(anchor.rendered().querySelector('a')?.id).toBe('section');
    expect(anchor.rendered().textContent).toBe('Hello');
  });

  it('rebuilds a separate Lexical state with original links, code and spacing', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      'Bonjour [monde](https://example.com) `x < y` fin',
      (value) => {
        state = value;
      }
    );
    expect(target.exclusions['inline-code'].atom).toBe(1);
    expect(target.blocks).toHaveLength(1);
    expect(target.blocks[0]).not.toContain('example.com');
    expect(target.blocks[0]).not.toContain('x &lt; y');
    target.apply([
      target.blocks[0].replace('Bonjour', 'Hello').replace('monde', 'world'),
    ]);
    const root = JSON.parse(state ?? '{}').root;
    const text = (node: { text?: string; children?: object[] }): string =>
      (node.text ?? '') + (node.children ?? []).map(text).join('');
    expect(text(root)).toBe('Hello world x < y fin');
    expect(state).toContain('https://example.com');
    target.restore();
    expect(state).toBeUndefined();
  });

  it('retains list, heading, table and code structure while replacing their text', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      '# Bonjour\n\n- Merci\n  - Encore\n\n| Salut | Monde |\n| --- | --- |\n| Texte | Francais |\n\n```js\nconst original = true;\n```',
      (value) => {
        state = value;
      }
    );
    expect(target.blocks.join('')).not.toContain('const original');
    expect(target.exclusions['code-block'].skip).toBe(1);
    target.apply(target.blocks);
    const original = JSON.parse(state ?? '{}');
    target.apply(
      target.blocks.map((block) =>
        block
          .replaceAll('Bonjour', 'Hello')
          .replaceAll('Merci', 'Thanks')
          .replaceAll('Encore', 'Again')
          .replaceAll('Salut', 'Hi')
      )
    );
    const translated = JSON.parse(state ?? '{}');
    const types = (node: {
      type: string;
      children?: { type: string }[];
    }): string[] => [node.type, ...(node.children ?? []).flatMap(types)];
    expect(types(translated.root)).toEqual(types(original.root));
    for (const word of ['Hello', 'Thanks', 'Again', 'Hi', 'const original'])
      expect(state).toContain(word);
  });

  it('leaves a null message block original without discarding its neighbour', () => {
    let state: string | undefined;
    const target = messageTranslationTarget(
      'Bonjour\n\nMerci **beaucoup**',
      (value) => {
        state = value;
      }
    );
    expect(target.blocks).toEqual([
      expect.stringContaining('Bonjour'),
      'Merci <b><strong>beaucoup</strong></b>',
    ]);
    target.apply([null, 'Thanks <strong>a lot</strong> <del>gone</del>']);
    expect(state).toContain('Bonjour');
    expect(state).toMatch(
      /"format":4[^}]*"text":"gone"|"text":"gone"[^}]*"format":4/
    );
    expect(state).toMatch(
      /"format":1[^}]*"text":"a lot"|"text":"a lot"[^}]*"format":1/
    );
  });

  it('keeps resolved citations as original atoms', async () => {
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
    expect(target.exclusions.inline.atom).toBe(1);
    expect(target.blocks.join('')).not.toContain('Cited document');
    target.apply(
      target.blocks.map((block) => block.replace('Bonjour', 'Hello'))
    );
    expect(state).toContain('Hello');
    expect(state).toContain('Cited document');
    expect(state).not.toContain('[[document-mention;');
  });

  const translationOptions = {
    language: () => 'en',
    scope: () => 'test',
    enabled: () => true,
    detectionText: () => FRENCH,
    onAlreadyInTarget: () => {},
    surface: 'channel' as const,
    message: () => ({ type: 'channel' as const, id: 'id' }),
  };
  const noTranslations = { alreadyInTarget: false, translations: [] };

  it('lazily discovers an excluded-only message without a request or error', async () => {
    let prepared = 0;
    let requests = 0;
    let errors = 0;
    const markdown = '```js\nconst value = 1;\n```';
    const { translation, dispose } = createRoot((dispose) => ({
      dispose,
      translation: createTranslation({
        ...translationOptions,
        content: () => markdown,
        prepare: () => {
          prepared++;
          return messageTranslationTarget(markdown, () => {});
        },
        translate: async () => {
          requests++;
          return ok(noTranslations);
        },
        onError: () => {
          errors++;
        },
      }),
    }));
    expect(prepared).toBe(0);
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(prepared).toBe(1);
    expect(requests).toBe(0);
    expect(errors).toBe(0);
    expect(translation.visible()).toBe(false);
    dispose();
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
          ...translationOptions,
          content,
          prepare: () => prepared,
          translate: async () => {
            requests++;
            return ok(noTranslations);
          },
          onError: () => {
            changes++;
          },
        }),
      };
    });
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    const pending = translation.toggle();
    expect(translation.pending()).toBe(true);
    setContent('Replacement');
    expect(translation.pending()).toBe(false);
    resolve({
      blocks: ['Bonjour'],
      exclusions: {},
      apply: () => {
        changes++;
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

  it('restores the original and reports content already in the viewer language', async () => {
    let restored = 0;
    let reported: string | undefined;
    const { translation, dispose } = createRoot((dispose) => ({
      dispose,
      translation: createTranslation({
        ...translationOptions,
        message: () => ({ type: 'channel' as const, id: 'already' }),
        content: () => 'Bonjour',
        prepare: () => ({
          blocks: ['Bonjour'],
          exclusions: {},
          apply: () => {},
          restore: () => {
            restored++;
          },
        }),
        translate: async () => ok({ alreadyInTarget: true, translations: [] }),
        onError: () => {},
        onAlreadyInTarget: (language) => {
          reported = language;
        },
      }),
    }));
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(reported).toBe('en');
    expect(restored).toBe(1);
    expect(translation.translated()).toBe(false);
    dispose();
  });

  it('keeps translations when only one batch is already in the viewer language', async () => {
    const long = 'a'.repeat(7_000);
    let applied: readonly (string | null)[] = [];
    let reported = false;
    let request = 0;
    const { translation, dispose } = createRoot((dispose) => ({
      dispose,
      translation: createTranslation({
        ...translationOptions,
        message: () => ({ type: 'channel' as const, id: 'mixed' }),
        content: () => 'Bonjour',
        prepare: () => ({
          blocks: [long, `${long}b`],
          exclusions: {},
          apply: (translations) => {
            applied = translations;
          },
          restore: () => {},
        }),
        translate: async () =>
          ok(
            request++ === 0
              ? { alreadyInTarget: true, translations: [null] }
              : { alreadyInTarget: false, translations: ['translated'] }
          ),
        onError: () => {},
        onAlreadyInTarget: () => {
          reported = true;
        },
      }),
    }));
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(request).toBe(2);
    expect(reported).toBe(false);
    expect(applied).toEqual([null, 'translated']);
    expect(translation.translated()).toBe(true);
    dispose();
  });
});
