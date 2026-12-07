import { createHeadlessEditor } from '@lexical/headless';
import { $createLinkNode, $isLinkNode } from '@lexical/link';
import { $isMarkNode } from '@lexical/mark';
import {
  $convertFromMarkdownString,
  $convertSelectionToMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import {
  $createLineBreakNode,
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isElementNode,
  type TextFormatType,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { SupportedNodeTypes } from '../node-list';
import {
  ALL_TRANSFORMERS,
  EXTERNAL_TRANSFORMERS,
  INTERNAL_TRANSFORMERS,
} from '../transformers';

const EXPORT_SETS = [
  INTERNAL_TRANSFORMERS,
  EXTERNAL_TRANSFORMERS,
  ALL_TRANSFORMERS,
];
const CODE_COLORS =
  'color: var(--md-text-red);background-color: var(--md-highlight-blue);';

type TextSpec = {
  formats: TextFormatType[];
  style?: string;
  text: string;
};

function createEditorFromText(specs: TextSpec[]) {
  const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      for (const { formats, style = '', text } of specs) {
        const textNode = $createTextNode(text).setStyle(style);
        for (const format of formats) {
          textNode.toggleFormat(format);
        }
        paragraph.append(textNode);
      }
      $getRoot().append(paragraph);
    },
    { discrete: true }
  );
  return editor;
}

function highlightedTextSpecs(count: number): TextSpec[] {
  return Array.from({ length: count }, (_, index) => ({
    formats: ['highlight'],
    style: index % 2 === 0 ? '' : 'background-color: var(--md-highlight-blue);',
    text: 'x',
  }));
}

function importMarkdown(markdown: string, transformers: Transformer[]) {
  const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
  editor.update(() => $convertFromMarkdownString(markdown, transformers), {
    discrete: true,
  });
  return editor;
}

function exportMarkdown(
  editor: ReturnType<typeof createHeadlessEditor>,
  transformers: Transformer[]
) {
  return editor
    .getEditorState()
    .read(() => $convertToMarkdownString(transformers));
}

function readTextSpecs(editor: ReturnType<typeof createHeadlessEditor>) {
  return editor.getEditorState().read(() =>
    $getRoot()
      .getAllTextNodes()
      .map((node) => ({
        formats: [
          'bold',
          'code',
          'italic',
          'underline',
          'highlight',
          'superscript',
          'subscript',
          'strikethrough',
        ].filter((format): format is TextFormatType => node.hasFormat(format)),
        text: node.getTextContent(),
      }))
  );
}

function readNonWhitespaceTextSpecs(
  editor: ReturnType<typeof createHeadlessEditor>
) {
  return readTextSpecs(editor)
    .map(({ formats, text }) => ({ formats, text: text.trim() }))
    .filter(({ text }) => text !== '');
}

describe('HTML text format Markdown transformers', () => {
  it('preserves typed HTML code tags as literal text', () => {
    const text = 'Type <code>foo</code> here.';
    const editor = createEditorFromText([{ formats: [], text }]);

    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
    ]) {
      expect(exportMarkdown(editor, transformers)).toBe(text);
      expect(readTextSpecs(importMarkdown(text, transformers))).toEqual([
        { formats: [], text },
      ]);
    }
  });

  it.each([
    ['underline', '<u>underline</u>'],
    ['superscript', '<sup>superscript</sup>'],
    ['subscript', '<sub>subscript</sub>'],
  ] as const)('serializes %s with paired HTML tags', (format, markdown) => {
    const editor = createEditorFromText([{ formats: [format], text: format }]);

    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(markdown);
    expect(exportMarkdown(editor, EXTERNAL_TRANSFORMERS)).toBe(markdown);
  });

  it('imports paired HTML tags as Lexical formats', () => {
    const markdown =
      '<u>underlined</u> <sup>superscript</sup> <sub>subscript</sub>';
    const editor = importMarkdown(markdown, ALL_TRANSFORMERS);

    expect(readTextSpecs(editor)).toEqual([
      { formats: ['underline'], text: 'underlined' },
      { formats: [], text: ' ' },
      { formats: ['superscript'], text: 'superscript' },
      { formats: [], text: ' ' },
      { formats: ['subscript'], text: 'subscript' },
    ]);
  });

  it('round-trips nested HTML and standard Markdown formats', () => {
    const markdown = '<u>plain **bold <sup>and raised</sup>**</u>';
    const imported = importMarkdown(markdown, ALL_TRANSFORMERS);
    const serialized = exportMarkdown(imported, INTERNAL_TRANSFORMERS);
    const roundTripped = importMarkdown(serialized, ALL_TRANSFORMERS);

    expect(
      roundTripped.getEditorState().read(() => $getRoot().getTextContent())
    ).toBe(imported.getEditorState().read(() => $getRoot().getTextContent()));
    expect(readNonWhitespaceTextSpecs(roundTripped)).toEqual(
      readNonWhitespaceTextSpecs(imported)
    );
  });

  it('keeps Markdown delimiters within HTML format boundaries', () => {
    const editor = createEditorFromText([
      { formats: ['bold'], text: 'bold ' },
      { formats: ['bold', 'underline'], text: 'and underlined' },
      { formats: ['italic', 'superscript'], text: ' raised' },
      { formats: ['italic'], text: ' and italic' },
    ]);
    const serialized = exportMarkdown(editor, INTERNAL_TRANSFORMERS);
    const roundTripped = importMarkdown(serialized, ALL_TRANSFORMERS);

    expect(serialized).toContain('**bold <u>and underlined</u>**');
    expect(serialized).toContain('*<sup>raised</sup> and italic*');
    expect(readNonWhitespaceTextSpecs(roundTripped)).toEqual(
      readNonWhitespaceTextSpecs(editor)
    );
  });

  it('round-trips HTML text formats inside external Markdown tables', () => {
    const markdown = '| <u>underlined</u> |\n| --- |';
    const imported = importMarkdown(markdown, EXTERNAL_TRANSFORMERS);

    expect(exportMarkdown(imported, EXTERNAL_TRANSFORMERS)).toContain(
      '<u>underlined</u>'
    );
  });

  it('serializes only the selected part of formatted text', () => {
    const editor = createEditorFromText([
      { formats: [], text: 'before ' },
      { formats: ['underline'], text: 'underlined' },
      { formats: [], text: ' after' },
    ]);

    editor.update(
      () => {
        $getRoot().getAllTextNodes()[1].select(2, 6);
      },
      { discrete: true }
    );

    expect(
      editor.read(() => {
        const selection = $getSelection();
        return $convertSelectionToMarkdownString(
          INTERNAL_TRANSFORMERS,
          selection
        );
      })
    ).toBe('<u>derl</u>');
  });
});

describe('text color and highlight Markdown', () => {
  it.each([
    {
      formats: [],
      style: 'color: var(--md-text-red);',
      markdown: '<span data-color="red">text</span>',
      external: 'text',
    },
    {
      formats: ['highlight'],
      style: '',
      markdown: '==text==',
      external: '<mark data-highlight="true">text</mark>',
    },
    {
      formats: ['highlight'],
      style: 'background-color: var(--md-highlight-blue);',
      markdown: '==<span data-highlight="blue">text</span>==',
      external: '<mark data-highlight="true">text</mark>',
    },
    {
      formats: ['highlight'],
      style:
        'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
      markdown: '==<span data-color="red" data-highlight="blue">text</span>==',
      external: '<mark data-highlight="true">text</mark>',
    },
  ] satisfies (Omit<TextSpec, 'text'> & {
    markdown: string;
    external: string;
  })[])('stores $markdown', ({ formats, style, markdown, external }) => {
    const editor = createEditorFromText([{ formats, style, text: 'text' }]);

    for (const transformers of [INTERNAL_TRANSFORMERS, ALL_TRANSFORMERS]) {
      expect(exportMarkdown(editor, transformers)).toBe(markdown);
      const imported = importMarkdown(markdown, transformers);
      expect(readTextSpecs(imported)).toEqual([{ formats, text: 'text' }]);
      expect(
        imported.read(() => $getRoot().getAllTextNodes()[0].getStyle())
      ).toBe(style);
    }
    expect(exportMarkdown(editor, EXTERNAL_TRANSFORMERS)).toBe(external);
  });

  it('preserves adjoining colors within shared bold, italic and highlight runs', () => {
    const editor = createEditorFromText([
      {
        formats: ['bold', 'italic', 'underline', 'highlight'],
        style: 'color: var(--md-text-red);',
        text: 'red',
      },
      {
        formats: ['bold', 'italic', 'highlight'],
        style: 'background-color: var(--md-highlight-pink);',
        text: 'pink',
      },
    ]);
    const markdown =
      '**==*<u><span data-color="red">red</span></u><span data-highlight="pink">pink</span>*==**';
    for (const source of [
      markdown,
      exportMarkdown(editor, INTERNAL_TRANSFORMERS),
    ]) {
      const imported = importMarkdown(source, INTERNAL_TRANSFORMERS);
      expect(readTextSpecs(imported)).toEqual([
        { formats: ['bold', 'italic', 'underline', 'highlight'], text: 'red' },
        { formats: ['bold', 'italic', 'highlight'], text: 'pink' },
      ]);
      expect(
        imported.read(() =>
          $getRoot()
            .getAllTextNodes()
            .map((node) => node.getStyle())
        )
      ).toEqual([
        'color: var(--md-text-red);',
        'background-color: var(--md-highlight-pink);',
      ]);
    }
  });

  it('keeps the content and default highlight when stored tokens are invalid', () => {
    const editor = importMarkdown(
      '<span data-color="not-a-color">first</span> ==<span data-color="blue" data-highlight="==">second</span>== <span data-highlight="">third</span>',
      INTERNAL_TRANSFORMERS
    );
    expect(editor.read(() => $getRoot().getTextContent())).toBe(
      'first second third'
    );
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(
      'first ==<span data-color="blue">second</span>== third'
    );
  });

  it('keeps literal tag text and equals signs inside colored text', () => {
    const editor = createEditorFromText([
      {
        formats: ['highlight'],
        style:
          'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
        text: 'x == y </span> </mark>',
      },
    ]);
    for (const transformers of [INTERNAL_TRANSFORMERS, EXTERNAL_TRANSFORMERS]) {
      const markdown = exportMarkdown(editor, transformers);
      const reloaded = importMarkdown(markdown, transformers);
      expect(readTextSpecs(reloaded)).toEqual([
        { formats: ['highlight'], text: 'x == y </span> </mark>' },
      ]);
    }
  });

  it('preserves colored link labels and bare URLs when reloaded', () => {
    const editor = importMarkdown(
      '[==<span data-color="red" data-highlight="blue">label</span>==](https://example.com) <span data-color="green">https://example.com/under_score</span>',
      INTERNAL_TRANSFORMERS
    );
    const reloaded = importMarkdown(
      exportMarkdown(editor, INTERNAL_TRANSFORMERS),
      INTERNAL_TRANSFORMERS
    );
    expect(
      reloaded.read(() =>
        $getRoot()
          .getAllTextNodes()
          .flatMap((node) => {
            const parent = node.getParent();
            if (!$isLinkNode(parent)) return [];
            return [[node.getTextContent(), node.getStyle(), parent.getURL()]];
          })
      )
    ).toEqual([
      [
        'label',
        'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
        'https://example.com',
      ],
      [
        'https://example.com/under_score',
        'color: var(--md-text-green);',
        'https://example.com/under_score',
      ],
    ]);
    expect(exportMarkdown(reloaded, EXTERNAL_TRANSFORMERS)).toBe(
      '[<mark data-highlight="true">label</mark>](https://example.com) [https://example.com/under_score](https://example.com/under_score)'
    );
  });

  it('imports external marks as highlights and keeps internal comment marks', () => {
    const markdown = '<mark>marked</mark>';
    const external = importMarkdown(markdown, EXTERNAL_TRANSFORMERS);
    expect(readTextSpecs(external)).toEqual([
      { formats: ['highlight'], text: 'marked' },
    ]);
    expect(exportMarkdown(external, INTERNAL_TRANSFORMERS)).toBe('==marked==');

    for (const transformers of [INTERNAL_TRANSFORMERS, ALL_TRANSFORMERS]) {
      const internal = importMarkdown(markdown, transformers);
      expect(
        internal.read(() =>
          $isMarkNode($getRoot().getAllTextNodes()[0].getParent())
        )
      ).toBe(true);
      expect(readTextSpecs(internal)).toEqual([
        { formats: [], text: 'marked' },
      ]);
    }
  });

  it.each([
    {
      name: 'highlighted code inside bold and italic neighbors',
      specs: [
        { formats: ['bold', 'italic'], text: 'pre ' },
        { formats: ['bold', 'code', 'highlight'], text: 'code' },
        { formats: ['bold', 'italic'], text: ' end' },
      ],
      bytes: '***pre* ==`code`== *end***',
      restored: 'pre ==code== end',
      code: 'code',
    },
    {
      name: 'escaped stars outside highlighted code',
      specs: [
        { formats: ['bold', 'italic'], text: 'left*' },
        { formats: ['bold', 'code', 'highlight'], text: '*a' },
        { formats: ['bold', 'italic'], text: '*right' },
      ],
      bytes: '***left\\**==`*a`==*\\*right***',
      restored: 'left*==*a==*right',
      code: '*a',
    },
    {
      name: 'highlighted code with edge spaces',
      specs: [
        { formats: [], text: 'pre' },
        { formats: ['bold', 'code', 'highlight'], text: ' x ' },
        { formats: [], text: 'end' },
      ],
      bytes: 'pre **==`x`==** end',
      restored: 'pre x end',
      code: 'x',
    },
    {
      name: 'code with all HTML-backed formats',
      specs: [
        { formats: [], text: 'pre ' },
        {
          formats: [
            'code',
            'highlight',
            'underline',
            'superscript',
            'subscript',
          ],
          text: 'code',
        },
        { formats: [], text: ' end' },
      ],
      bytes: 'pre ==`<u><sub>code</sub></u>`== end',
      restored: 'pre <u><sub>code</sub></u> end',
      code: '<u><sub>code</sub></u>',
    },
  ] satisfies {
    name: string;
    specs: TextSpec[];
    bytes: string;
    restored: string;
    code: string;
  }[])(
    'keeps the native path for $name',
    ({ specs, bytes, restored, code }) => {
      for (const transformers of EXPORT_SETS) {
        for (const style of ['', CODE_COLORS]) {
          const editor = createEditorFromText(
            specs.map((spec) =>
              spec.formats.includes('code') ? { ...spec, style } : spec
            )
          );
          const markdown = exportMarkdown(editor, transformers);
          expect(markdown).toBe(bytes);
          const reloaded = importMarkdown(markdown, transformers);
          expect(reloaded.read(() => $getRoot().getTextContent())).toBe(
            restored
          );
          expect(
            readTextSpecs(reloaded).filter(({ formats }) =>
              formats.includes('code')
            )
          ).toEqual([expect.objectContaining({ text: code })]);
        }
      }
    }
  );

  it('imports native emphasis and escaped stars around existing inline code', () => {
    const markdown = '***left\\**`*a`*\\*right***';
    for (const transformers of EXPORT_SETS) {
      expect(readTextSpecs(importMarkdown(markdown, transformers))).toEqual([
        { text: 'left*', formats: ['bold', 'italic'] },
        { text: '*a', formats: ['bold', 'code'] },
        { text: '*right', formats: ['bold', 'italic'] },
      ]);
    }
  });

  it('uses only the native spaces before a line break after code', () => {
    const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
    editor.update(
      () =>
        $getRoot().append(
          $createParagraphNode().append(
            $createTextNode('x'),
            $createTextNode('yes  ').setFormat('code').setStyle(CODE_COLORS),
            $createLineBreakNode(),
            $createTextNode('end')
          )
        ),
      { discrete: true }
    );
    for (const transformers of EXPORT_SETS) {
      expect(exportMarkdown(editor, transformers)).toBe('x`yes`  \nend');
    }
  });

  it('leaves the trailing space of an ordinary highlight outside its wrapper', () => {
    const editor = createEditorFromText([
      { formats: ['highlight'], text: 'pre ' },
      { formats: ['code'], text: 'code' },
    ]);
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(
      '==pre== `code`'
    );
    expect(exportMarkdown(editor, ALL_TRANSFORMERS)).toBe('==pre== `code`');
    expect(exportMarkdown(editor, EXTERNAL_TRANSFORMERS)).toBe(
      '<mark data-highlight="true">pre</mark> `code`'
    );
  });

  it.each(['bold', 'italic', 'strikethrough'] as const)(
    'round-trips styled code and ordinary text sharing %s',
    (emphasis) => {
      const editor = createEditorFromText([
        {
          formats: [emphasis, 'highlight'],
          style: 'background-color: var(--md-highlight-blue);',
          text: 'pre ',
        },
        {
          formats: [emphasis, 'code', 'highlight'],
          style: CODE_COLORS,
          text: 'a==b\\',
        },
        {
          formats: [emphasis],
          style: 'color: var(--md-text-red);',
          text: ' end',
        },
      ]);
      for (const transformers of EXPORT_SETS) {
        const markdown = exportMarkdown(editor, transformers);
        const restored = importMarkdown(markdown, ALL_TRANSFORMERS);
        expect(
          restored.read(() => $getRoot().getTextContent()),
          markdown
        ).toBe('pre a==b\\ end');
        const [code] = readTextSpecs(restored).filter(({ formats }) =>
          formats.includes('code')
        );
        expect(code, markdown).toEqual(
          expect.objectContaining({ text: 'a==b\\' })
        );
        expect(code.formats, markdown).toContain(emphasis);
        expect(
          restored.read(() =>
            $getRoot()
              .getAllTextNodes()
              .find((node) => node.hasFormat('code'))
              ?.getStyle()
          )
        ).toBe('');
      }
    }
  );

  it('keeps styled code between a styled link and highlighted text', () => {
    const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
    editor.update(
      () => {
        const before = $createTextNode('left*')
          .setFormat('highlight')
          .setStyle(CODE_COLORS);
        const code = $createTextNode('a=b')
          .setFormat('code')
          .toggleFormat('highlight')
          .setStyle(CODE_COLORS);
        const after = $createTextNode('*right')
          .setFormat('highlight')
          .setStyle(CODE_COLORS);
        $getRoot().append(
          $createParagraphNode().append(
            $createLinkNode('https://example.com').append(before),
            code,
            after
          )
        );
      },
      { discrete: true }
    );

    for (const transformers of EXPORT_SETS) {
      const markdown = exportMarkdown(editor, transformers);
      for (const importer of [transformers, ALL_TRANSFORMERS]) {
        const restored = importMarkdown(markdown, importer);
        expect(
          restored.read(() => $getRoot().getTextContent()),
          markdown
        ).toBe('left*a=b*right');
        expect(readTextSpecs(restored), markdown).toEqual([
          { formats: ['highlight'], text: 'left*' },
          expect.objectContaining({
            formats: expect.arrayContaining(['code']),
            text: 'a=b',
          }),
          { formats: ['highlight'], text: '*right' },
        ]);
      }
    }
  });

  it.each(['plain', 'bold', 'highlight'] as const)(
    'preserves backslash pairs in %s code between colored highlights',
    (format) => {
      const code = 'a\\\\';
      const editor = createEditorFromText([
        { formats: ['highlight'], style: CODE_COLORS, text: 'left' },
        {
          formats: format === 'plain' ? ['code'] : ['code', format],
          style: CODE_COLORS,
          text: code,
        },
        { formats: ['highlight'], style: CODE_COLORS, text: 'right' },
      ]);
      for (const exporters of EXPORT_SETS) {
        const markdown = exportMarkdown(editor, exporters);
        expect(markdown).toContain(code + '`');
        for (const importers of new Set([exporters, ALL_TRANSFORMERS])) {
          const restored = importMarkdown(markdown, importers);
          expect(
            restored.read(() => $getRoot().getTextContent()),
            markdown
          ).toBe('left' + code + 'right');
          expect(
            readTextSpecs(restored).filter(({ formats }) =>
              formats.includes('code')
            ),
            markdown
          ).toEqual([
            {
              formats:
                format === 'bold'
                  ? ['bold', 'code']
                  : format === 'highlight'
                    ? ['code', 'highlight']
                    : ['code'],
              text: code,
            },
          ]);
        }
      }
    }
  );

  it.each([
    ['<span data-color="red">', '</span>'],
    ['<mark data-highlight="true">', '</mark>'],
  ])('keeps %s literal inside backticks', (open, close) => {
    const literal = open + 'literal' + close;
    const markdown = '`' + literal + '`' + open + 'styled' + close;
    for (const transformers of EXPORT_SETS) {
      const editor = importMarkdown(markdown, transformers);
      const highlighted = open.startsWith('<mark');
      expect(readTextSpecs(editor)).toEqual([
        { formats: ['code'], text: literal },
        { formats: highlighted ? ['highlight'] : [], text: 'styled' },
      ]);
      expect(
        editor.read(() => $getRoot().getAllTextNodes()[1].getStyle())
      ).toBe(highlighted ? '' : 'color: var(--md-text-red);');
    }
  });

  it.each([
    { code: 'a\\\\b', formats: ['code'], expected: 'a\\\\b' },
    { code: 'a\\*&#61;', formats: ['code'], expected: 'a\\*&#61;' },
    { code: 'a\\\\', formats: ['code', 'underline'], expected: '<u>a\\\\</u>' },
  ] satisfies { code: string; formats: TextFormatType[]; expected: string }[])(
    'preserves the literal native code payload $expected beside wrappers',
    ({ code, formats, expected }) => {
      const editor = createEditorFromText([
        { formats: ['highlight'], style: CODE_COLORS, text: 'left' },
        { formats, text: code },
        { formats: ['highlight'], style: CODE_COLORS, text: 'right' },
      ]);
      for (const exporters of EXPORT_SETS) {
        const markdown = exportMarkdown(editor, exporters);
        for (const importers of new Set([exporters, ALL_TRANSFORMERS])) {
          const restored = importMarkdown(markdown, importers);
          expect(readTextSpecs(restored), markdown).toEqual([
            { formats: ['highlight'], text: 'left' },
            { formats: ['code'], text: expected },
            { formats: ['highlight'], text: 'right' },
          ]);
        }
      }
    }
  );

  it('does not close a color span with a literal tag inside backticks', () => {
    const markdown = '<span data-color="red">left `a</span>b` right';
    for (const transformers of EXPORT_SETS) {
      const restored = importMarkdown(markdown, transformers);
      expect(readTextSpecs(restored)).toEqual([
        { formats: [], text: '<span data-color="red">left ' },
        { formats: ['code'], text: 'a</span>b' },
        { formats: [], text: ' right' },
      ]);
    }
  });

  it('continues native emphasis through an external highlight after code with edge spaces', () => {
    const editor = createEditorFromText([
      { formats: ['code', 'italic'], style: CODE_COLORS, text: ' x ' },
      { formats: ['highlight', 'italic'], text: 'right' },
    ]);
    const markdown = exportMarkdown(editor, EXTERNAL_TRANSFORMERS);
    expect(markdown).toBe(' *`x` ==right==*');
    for (const transformers of [EXTERNAL_TRANSFORMERS, ALL_TRANSFORMERS]) {
      const restored = importMarkdown(markdown, transformers);
      expect(restored.read(() => $getRoot().getTextContent())).toBe(' x right');
      expect(readNonWhitespaceTextSpecs(restored)).toEqual([
        { formats: ['code', 'italic'], text: 'x' },
        { formats: ['italic', 'highlight'], text: 'right' },
      ]);
    }
  });

  it('closes a native highlighted code run after an external highlight with leading space', () => {
    const editor = createEditorFromText([
      { formats: ['highlight'], text: 'left ' },
      { formats: ['code', 'highlight'], style: CODE_COLORS, text: ' x ' },
      { formats: ['highlight'], text: ' right' },
    ]);
    const markdown = exportMarkdown(editor, EXTERNAL_TRANSFORMERS);
    expect(markdown).toBe(
      '<mark data-highlight="true">left</mark>  ==`x`  right=='
    );
    for (const transformers of [EXTERNAL_TRANSFORMERS, ALL_TRANSFORMERS]) {
      const restored = importMarkdown(markdown, transformers);
      expect(restored.read(() => $getRoot().getTextContent())).toBe(
        'left  x  right'
      );
      expect(readNonWhitespaceTextSpecs(restored)).toEqual([
        { formats: ['highlight'], text: 'left' },
        { formats: ['code', 'highlight'], text: 'x' },
        { formats: ['highlight'], text: 'right' },
      ]);
    }
  });

  it('preserves a literal import token lookalike before code and a named highlight', () => {
    const specs: TextSpec[] = [
      { formats: [], text: '!\uFDD0700\uFDD1! prefix ' },
      { formats: ['code'], text: 'a\\\\b' },
      {
        formats: ['highlight'],
        style: 'background-color: var(--md-highlight-blue);',
        text: 'end',
      },
    ];
    const editor = createEditorFromText(specs);
    const expected = specs.map(({ formats, text }) => ({ formats, text }));
    for (const exporters of EXPORT_SETS) {
      const markdown = exportMarkdown(editor, exporters);
      for (const importers of new Set([exporters, ALL_TRANSFORMERS])) {
        expect(
          readTextSpecs(importMarkdown(markdown, importers)),
          markdown
        ).toEqual(expected);
      }
    }
  });

  it('keeps shared bold around bold-italic code and a named highlight', () => {
    const editor = createEditorFromText([
      { formats: ['bold'], text: 'left*' },
      {
        formats: ['bold', 'code', 'italic'],
        style: 'color: var(--md-text-red);',
        text: 'code',
      },
      {
        formats: ['bold', 'highlight'],
        style: 'background-color: var(--md-highlight-blue);',
        text: '*right',
      },
    ]);
    for (const exporters of EXPORT_SETS) {
      const markdown = exportMarkdown(editor, exporters);
      for (const importers of new Set([exporters, ALL_TRANSFORMERS])) {
        const imported = importMarkdown(markdown, importers);
        expect(readTextSpecs(imported), markdown).toEqual([
          { formats: ['bold'], text: 'left*' },
          { formats: ['bold', 'code', 'italic'], text: 'code' },
          { formats: ['bold', 'highlight'], text: '*right' },
        ]);
        expect(
          imported.read(() => $getRoot().getAllTextNodes()[2].getStyle())
        ).toBe(
          exporters === EXTERNAL_TRANSFORMERS
            ? ''
            : 'background-color: var(--md-highlight-blue);'
        );
      }
    }
  });

  it('skips native highlight delimiters inside inline code', () => {
    for (const transformers of EXPORT_SETS) {
      expect(
        readTextSpecs(importMarkdown('==a `b==c` d==', transformers))
      ).toEqual([
        { formats: ['highlight'], text: 'a ' },
        { formats: ['code', 'highlight'], text: 'b==c' },
        { formats: ['highlight'], text: ' d' },
      ]);
    }
  });

  it.each([false, true])(
    'exports long runs of highlighted text in linear time (adjacent styled code: %s)',
    (code) => {
      const withLastNode = (count: number) => {
        const specs = highlightedTextSpecs(count);
        if (code) specs.push({ formats: ['code', 'bold'], text: 'end' });
        return specs;
      };
      const small = createEditorFromText(withLastNode(1000));
      const large = createEditorFromText(withLastNode(4000));
      exportMarkdown(small, INTERNAL_TRANSFORMERS);
      const exported = exportMarkdown(large, INTERNAL_TRANSFORMERS);
      expect(exported.endsWith('**`end`**')).toBe(code);
      expect(exported.replace(/<[^>]*>/g, '').match(/x/g)).toHaveLength(4000);
      const measure = (editor: ReturnType<typeof createHeadlessEditor>) => {
        return Math.min(
          ...Array.from({ length: 3 }, () => {
            const start = performance.now();
            exportMarkdown(editor, INTERNAL_TRANSFORMERS);
            return performance.now() - start;
          })
        );
      };
      expect(measure(large)).toBeLessThan(measure(small) * 8 + 40);
    }
  );

  it.each([
    ['x&#61;y', 'background-color: var(--md-highlight-blue);'],
    ['x=y', 'background-color: var(--md-highlight-blue);'],
    ['x&amp;y', 'background-color: var(--md-highlight-blue);'],
    ['x&#61;y', ''],
  ])(
    'preserves highlighted %s through Markdown storage and paste (%s)',
    (text, style) => {
      const editor = createEditorFromText([
        {
          formats: ['highlight'],
          style,
          text,
        },
      ]);
      const copy = exportMarkdown(editor, EXTERNAL_TRANSFORMERS);
      expect(readTextSpecs(importMarkdown(copy, ALL_TRANSFORMERS))).toEqual([
        { formats: ['highlight'], text },
      ]);
      const saved = exportMarkdown(editor, INTERNAL_TRANSFORMERS);
      const reloaded = importMarkdown(saved, ALL_TRANSFORMERS);
      expect(readTextSpecs(reloaded)).toEqual([
        { formats: ['highlight'], text },
      ]);
      expect(
        reloaded.read(() => $getRoot().getAllTextNodes()[0].getStyle())
      ).toBe(style);
    }
  );

  it('preserves a plain highlight through external Markdown copy and combined paste', () => {
    const editor = createEditorFromText([
      { formats: ['highlight'], text: 'word' },
    ]);
    const copy = exportMarkdown(editor, EXTERNAL_TRANSFORMERS);
    expect(readTextSpecs(importMarkdown(copy, ALL_TRANSFORMERS))).toEqual([
      { formats: ['highlight'], text: 'word' },
    ]);
  });

  it('uses the same color and highlight forms inside table cells', () => {
    const editor = importMarkdown(
      '| ==<span data-color="red" data-highlight="blue">cell</span>== |\n| --- |',
      ALL_TRANSFORMERS
    );
    const internal = exportMarkdown(editor, INTERNAL_TRANSFORMERS);
    expect(internal).toContain(
      '==<span data-color="red" data-highlight="blue">cell</span>=='
    );
    const reloaded = importMarkdown(internal, INTERNAL_TRANSFORMERS);
    expect(exportMarkdown(reloaded, EXTERNAL_TRANSFORMERS)).toBe(
      '| <mark data-highlight="true">cell</mark> |\n| --- |'
    );
    const external = importMarkdown(
      '| <mark>cell</mark> |\n| --- |',
      EXTERNAL_TRANSFORMERS
    );
    expect(readTextSpecs(external)).toEqual([
      { formats: ['highlight'], text: 'cell' },
    ]);
    const combined = importMarkdown(
      '| <mark>cell</mark> |\n| --- |',
      ALL_TRANSFORMERS
    );
    expect(
      combined.read(() =>
        $isMarkNode($getRoot().getAllTextNodes()[0].getParent())
      )
    ).toBe(true);
  });

  it('preserves the style on a copied range and emits nothing for a caret', () => {
    const editor = createEditorFromText([
      {
        formats: ['highlight'],
        style: 'background-color: var(--md-highlight-blue);',
        text: 'before picked after',
      },
    ]);

    editor.update(() => $getRoot().getAllTextNodes()[0].select(7, 13), {
      discrete: true,
    });
    const copy = editor.read(() =>
      $convertSelectionToMarkdownString(INTERNAL_TRANSFORMERS, $getSelection())
    );
    expect(copy).toBe('==<span data-highlight="blue">picked</span>==');
    const pasted = importMarkdown(copy, ALL_TRANSFORMERS);
    expect(readTextSpecs(pasted)).toEqual([
      { formats: ['highlight'], text: 'picked' },
    ]);
    expect(pasted.read(() => $getRoot().getAllTextNodes()[0].getStyle())).toBe(
      'background-color: var(--md-highlight-blue);'
    );

    editor.update(() => $getRoot().getAllTextNodes()[0].select(4, 4), {
      discrete: true,
    });
    expect(
      editor.read(() =>
        $convertSelectionToMarkdownString(
          INTERNAL_TRANSFORMERS,
          $getSelection()
        )
      )
    ).toBe('');
  });

  it('copies selected inline code without its color', () => {
    const editor = createEditorFromText([
      {
        formats: ['code'],
        style: 'color: var(--md-text-red);',
        text: 'before b=c after',
      },
    ]);
    editor.update(() => $getRoot().getAllTextNodes()[0].select(7, 10), {
      discrete: true,
    });
    const copy = editor.read(() =>
      $convertSelectionToMarkdownString(INTERNAL_TRANSFORMERS, $getSelection())
    );
    expect(copy).toBe('`b=c`');
    const pasted = importMarkdown(copy, ALL_TRANSFORMERS);
    expect(readTextSpecs(pasted)).toEqual([{ formats: ['code'], text: 'b=c' }]);
    expect(pasted.read(() => $getRoot().getAllTextNodes()[0].getStyle())).toBe(
      ''
    );
  });
});

describe('block alignment Markdown', () => {
  it.each([
    ['Use <!-- align: center -->', 'Use <!-- align: center -->'],
    [
      '# End of heading <!-- align: center -->',
      'End of heading <!-- align: center -->',
    ],
    [
      'prefix\nnext one <!-- align: center -->',
      'prefix\nnext one <!-- align: center -->',
    ],
  ])(
    'preserves pre-feature alignment-like comments when pasting %s',
    (source, visible) => {
      const editor = importMarkdown(source, ALL_TRANSFORMERS);
      expect(editor.read(() => $getRoot().getTextContent())).toBe(visible);
      expect(editor.getEditorState().toJSON().root.children).toMatchObject([
        { format: '' },
      ]);
    }
  );

  it.each([
    ['paragraph', 'Some **text**', 'center', 'Some text'],
    ['heading', '# Title', 'right', 'Title'],
    ['heading', '## Title', 'center', 'Title'],
    ['heading', '### Title', 'right', 'Title'],
    ['heading', '#### Title', 'center', 'Title'],
    ['heading', '##### Title', 'right', 'Title'],
    ['heading', '###### Title', 'center', 'Title'],
  ] as const)(
    'round-trips %s alignment in %s',
    (type, text, format, visibleText) => {
      const markdown = `${text} <!-- md-align: ${format} -->`;
      for (const transformers of [INTERNAL_TRANSFORMERS, ALL_TRANSFORMERS]) {
        const editor = importMarkdown(markdown, transformers);
        expect(editor.getEditorState().toJSON().root.children).toMatchObject([
          { type, format },
        ]);
        expect(editor.read(() => $getRoot().getTextContent())).toBe(
          visibleText
        );
        expect(exportMarkdown(editor, transformers)).toBe(markdown);
        expect(exportMarkdown(editor, EXTERNAL_TRANSFORMERS)).toBe(text);
      }
    }
  );

  it('keeps alignment-like text in list items, quotes and table cells', () => {
    const editor = importMarkdown(
      '- list <!-- md-align: center -->\n\n> **quote** <!-- md-align: right -->\n\n| cell <!-- md-align: center --> |\n| --- |',
      ALL_TRANSFORMERS
    );
    expect(
      editor.read(() =>
        $getRoot()
          .getAllTextNodes()
          .map((node) => {
            const parent = node.getParent();
            return [
              node.getTextContent(),
              $isElementNode(parent) && parent.getFormatType(),
            ];
          })
      )
    ).toEqual([
      ['list <!-- md-align: center -->', ''],
      ['quote', ''],
      [' <!-- md-align: right -->', ''],
      ['cell <!-- md-align: center -->', ''],
    ]);
  });

  it.each([
    [
      'one <!-- md-align: center -->**tail**',
      'one <!-- md-align: center -->tail',
    ],
    ['\\<!-- md-align: right -->', '<!-- md-align: right -->'],
  ])('keeps literal alignment-like paragraph text in %s', (source, visible) => {
    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
    ]) {
      const editor = importMarkdown(source, transformers);
      expect(editor.read(() => $getRoot().getTextContent())).toBe(visible);
      expect(editor.getEditorState().toJSON().root.children).toMatchObject([
        { type: 'paragraph', format: '' },
      ]);
    }
  });

  it('keeps an alignment-like label in pipe table headers', () => {
    for (const transformers of [ALL_TRANSFORMERS, EXTERNAL_TRANSFORMERS]) {
      const editor = importMarkdown(
        '| <!-- md-align: center --> |\n| --- |',
        transformers
      );
      expect(readTextSpecs(editor)).toEqual([
        { formats: [], text: '<!-- md-align: center -->' },
      ]);
    }
  });

  it('escapes literal trailing markers on export', () => {
    const text = 'Explain <!-- md-align: center -->';
    const original = createEditorFromText([{ formats: [], text }]);
    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
    ]) {
      const markdown = exportMarkdown(original, transformers);
      expect(markdown).toBe('Explain &#60;!-- md-align: center -->');
      const reloaded = importMarkdown(markdown, ALL_TRANSFORMERS);
      expect(readTextSpecs(reloaded)).toEqual([{ formats: [], text }]);
      expect(reloaded.getEditorState().toJSON().root.children).toMatchObject([
        { type: 'paragraph', format: '' },
      ]);
    }
  });

  it('preserves alignment for empty paragraphs and paragraphs with line breaks', () => {
    const markdown =
      'first <!-- md-align: center -->  \nsecond\n\n<!-- md-align: right -->\n\nafter';
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
    expect(editor.getEditorState().toJSON().root.children).toMatchObject([
      { type: 'paragraph', format: 'center' },
      { type: 'paragraph', format: 'right' },
      { type: 'paragraph', format: '' },
    ]);
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(markdown);
  });

  it('leaves alignment comments inside code as literal text', () => {
    const markdown =
      '`<!-- md-align: center -->`\n\n```\ntext <!-- md-align: right -->\n```';
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
    expect(editor.getEditorState().toJSON().root.children).toMatchObject([
      { type: 'paragraph', format: '' },
      { type: 'code', format: '' },
    ]);
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(markdown);
  });
});
