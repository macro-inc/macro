// @vitest-environment jsdom

import {
  detectLanguage,
  shouldOfferTranslation,
} from '@app/features/message-translation/core/detect-language';
import type {
  Translation,
  TranslationReply,
  TranslationSource,
} from '@app/features/message-translation/core/translation';
import {
  TranslationControl,
  TranslationProvider,
  translationFeatureRequested,
  useTranslation,
} from '@app/features/message-translation/message-translation';
import { createScopeTranslation } from '@app/features/message-translation/primitives/create-scope-translation';
import { createTranslation } from '@app/features/message-translation/primitives/create-translation';
import { emailDetectionText } from '@app/features/message-translation/primitives/language-detection';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { StaticMarkdown } from '@core/component/LexicalMarkdown/component/core/StaticMarkdown';
import { cleanup, render } from '@solidjs/testing-library';
import { ok, type Result } from 'neverthrow';
import { createComponent, createRoot, createSignal, type JSX } from 'solid-js';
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

describe('message translation', () => {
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

  it('reads email prose without signatures, quoted history, hidden text or code', () => {
    const text = emailDetectionText(
      '<div><p>Bonjour <code>x()</code></p><div style="display:none">Preheader</div><div class="gmail_signature">Sig</div><div class="gmail_quote">Quoted</div></div><p>Merci</p><div id="divRplyFwdMsg">From</div><p>History</p>'
    );
    expect(text.replace(/\s+/g, ' ').trim()).toBe('Bonjour Merci');
    expect(emailDetectionText('<p>Salut</p>--<br><p>Sig</p>').trim()).toBe(
      'Salut'
    );
  });

  const channelSource = (content = FRENCH): TranslationSource => ({
    message: { type: 'channel', id: 'id' },
    format: 'markdown',
    content,
  });
  const capabilities = {
    language: () => 'en',
    scope: () => 'test',
    onAlreadyInTarget: () => {},
    onError: () => {},
  };
  const translationOptions = {
    ...capabilities,
    enabled: () => true,
    source: () => channelSource(),
  };
  type Reply = Result<TranslationReply, never>;
  const translated = (content: string, format = 'markdown' as const): Reply =>
    ok({ alreadyInTarget: false, format, content });

  function mount(
    overrides: Partial<Parameters<typeof createTranslation>[0]> & {
      translate: () => Promise<Reply>;
    }
  ) {
    const shown: (string | undefined)[] = [];
    const root = createRoot((dispose) => ({
      dispose,
      translation: createTranslation({
        ...translationOptions,
        show: (content) => shown.push(content),
        ...overrides,
      }),
    }));
    return { ...root, shown };
  }

  it('shows the translated message, then the original, without a second request', async () => {
    let requests = 0;
    const { translation, shown, dispose } = mount({
      translate: async () => {
        requests++;
        return translated('Hello everyone');
      },
    });
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(translation.translated()).toBe(true);
    await translation.toggle();
    await translation.toggle();
    expect(requests).toBe(1);
    expect(shown).toEqual(['Hello everyone', undefined, 'Hello everyone']);
    dispose();
    expect(shown.at(-1)).toBeUndefined();
  });

  it('ignores a reply for a replaced message', async () => {
    let resolve!: (reply: Reply) => void;
    const reply = new Promise<Reply>((ready) => {
      resolve = ready;
    });
    let errors = 0;
    const { translation, setContent, shown, dispose } = createRoot(
      (dispose) => {
        const [content, setContent] = createSignal(FRENCH);
        const shown: (string | undefined)[] = [];
        return {
          dispose,
          setContent,
          shown,
          translation: createTranslation({
            ...translationOptions,
            source: () => channelSource(content()),
            show: (value) => shown.push(value),
            translate: () => reply,
            onError: () => {
              errors++;
            },
          }),
        };
      }
    );
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    const pending = translation.toggle();
    expect(translation.pending()).toBe(true);
    setContent(`${FRENCH} !`);
    expect(translation.pending()).toBe(false);
    resolve(translated('Hello'));
    await pending;
    expect(shown.filter((value) => value !== undefined)).toEqual([]);
    expect(errors).toBe(0);
    dispose();
  });

  it('reports content already in the viewer language and keeps the original', async () => {
    let reported: string | undefined;
    const { translation, shown, dispose } = mount({
      translate: async () => ok({ alreadyInTarget: true }),
      onAlreadyInTarget: (language) => {
        reported = language;
      },
    });
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(reported).toBe('en');
    expect(shown).toEqual([]);
    expect(translation.translated()).toBe(false);
    dispose();
  });

  it('fails a reply in a format the surface does not render', async () => {
    let errors = 0;
    const { translation, shown, dispose } = mount({
      translate: async () => translated('<p>Hello</p>', 'html' as never),
      onError: (error) => {
        errors++;
        expect(error.kind).toBe('invalid-response');
      },
    });
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(errors).toBe(1);
    expect(shown).toEqual([]);
    expect(translation.translated()).toBe(false);
    dispose();
  });
});

describe('message translation in view state', () => {
  it('shows a translation without changing the stored message, and drops it while editing', async () => {
    const stored: TranslationSource = {
      message: { type: 'email', id: 'email' },
      format: 'html',
      content: `<p>${FRENCH}</p>`,
    };
    const original = structuredClone(stored);
    // An edited message has no source, as `Message.Root` gives it.
    const [editing, setEditing] = createSignal(false);
    const { translation, dispose } = createRoot((dispose) => ({
      dispose,
      translation: createScopeTranslation(
        () => (editing() ? undefined : stored),
        {
          capabilities: {
            language: () => 'en',
            scope: () => 'test',
            onAlreadyInTarget: () => {},
            onError: () => {},
            translate: async () =>
              ok({
                alreadyInTarget: false,
                format: 'html',
                content: '<p>Hello everyone</p>',
              }),
          },
          enabled: () => true,
        }
      ),
    }));
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(translation.content()).toBe('<p>Hello everyone</p>');
    expect(stored).toEqual(original);
    setEditing(true);
    expect(translation.content()).toBeUndefined();
    expect(translation.visible()).toBe(false);
    // After the edit the original stays until the reader asks again.
    setEditing(false);
    expect(translation.content()).toBeUndefined();
    expect(translation.translated()).toBe(false);
    await vi.waitFor(() => expect(translation.visible()).toBe(true));
    await translation.toggle();
    expect(translation.content()).toBe('<p>Hello everyone</p>');
    await translation.toggle();
    expect(translation.content()).toBeUndefined();
    dispose();
  });
});

describe('message translation with its flag off', () => {
  // An unstarted PostHog client answers at once with every flag off, as a
  // build without PostHog does.
  const withFlags = (children: () => JSX.Element) =>
    createComponent(AnalyticsContextProvider, {
      get children() {
        return createComponent(PosthogProvider, {
          get children() {
            return children();
          },
        });
      },
    });

  it('renders the stored body, no control, and never detects or requests', async () => {
    const fetch = vi.spyOn(globalThis, 'fetch');
    const idle = vi.spyOn(globalThis, 'setTimeout');
    const markdown = `${FRENCH}\n\n**Merci**`;
    let translation!: Translation;
    let email!: Translation;
    const flagged = render(() =>
      withFlags(() =>
        createComponent(TranslationProvider, {
          source: () => ({
            message: { type: 'channel', id: 'message' },
            format: 'markdown',
            content: markdown,
          }),
          get children() {
            translation = useTranslation();
            return [
              createComponent(StaticMarkdown, {
                get markdown() {
                  return translation.content() ?? markdown;
                },
                target: 'internal',
              }),
              createComponent(TranslationControl, {}),
              createComponent(TranslationProvider, {
                source: () => ({
                  message: { type: 'email', id: 'email' },
                  format: 'html',
                  content: `<p>${FRENCH}</p>`,
                }),
                get children() {
                  email = useTranslation();
                  return createComponent(TranslationControl, {
                    surface: 'email',
                  });
                },
              }),
            ];
          },
        })
      )
    );
    const plain = render(() =>
      createComponent(StaticMarkdown, { markdown, target: 'internal' })
    );
    // With the flag on, every eligible message asks for the feature at once.
    expect(translationFeatureRequested()).toBe(false);
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(flagged.container.innerHTML).toBe(plain.container.innerHTML);
    expect(
      flagged.container.querySelector('[data-message-translation]')
    ).toBeNull();
    expect(translationFeatureRequested()).toBe(false);
    expect(email.visible()).toBe(false);
    await email.toggle();
    expect(email.content()).toBeUndefined();
    expect(translation.visible()).toBe(false);
    await translation.toggle();
    expect(translation.content()).toBeUndefined();
    expect(fetch).not.toHaveBeenCalled();
    // Detection would wait for an idle slot (a 50 ms timer in jsdom).
    expect(idle.mock.calls.some(([, delay]) => delay === 50)).toBe(false);
    fetch.mockRestore();
    idle.mockRestore();
    cleanup();
  });
});
