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
  $createTabNode,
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

function markdownSpecs(specs: TextSpec[], external = false): TextSpec[] {
  return specs.map((spec) =>
    spec.formats.includes('code')
      ? { ...spec, formats: spec.formats.filter(isNativeCodeFormat), style: '' }
      : external
        ? { ...spec, style: '' }
        : spec
  );
}

function isNativeCodeFormat(format: TextFormatType): boolean {
  return ['code', 'bold', 'italic', 'strikethrough'].includes(format);
}

function expectStyledRoundTrip(specs: TextSpec[]) {
  const editor = createEditorFromText(specs);
  const internal = createEditorFromText(markdownSpecs(specs));
  const external = createEditorFromText(markdownSpecs(specs, true));
  for (const [transformers, expected] of [
    [INTERNAL_TRANSFORMERS, internal],
    [EXTERNAL_TRANSFORMERS, external],
  ] as const) {
    const markdown = exportMarkdown(editor, transformers);
    for (const importer of [transformers, ALL_TRANSFORMERS]) {
      const restored = importMarkdown(markdown, importer);
      expect(
        restored.read(() => $getRoot().getTextContent()),
        markdown
      ).toBe(specs.map(({ text }) => text).join(''));
      expect(readTextSpecs(restored), markdown).toEqual(
        readTextSpecs(expected)
      );
      expect(
        restored.read(() =>
          $getRoot()
            .getAllTextNodes()
            .map((node) => node.getStyle())
        ),
        markdown
      ).toEqual(
        expected.read(() =>
          $getRoot()
            .getAllTextNodes()
            .map((node) => node.getStyle())
        )
      );
    }
  }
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
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(markdown);
    const imported = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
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

  it('writes one native code span across colored and highlighted slices', () => {
    const specs: TextSpec[] = [
      { formats: ['code'], text: 'a(' },
      {
        formats: ['code', 'highlight'],
        style: 'color: var(--md-text-red);',
        text: ' b` </span> == ',
      },
      { formats: ['code'], text: ')' },
    ];

    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
    ]) {
      expect(exportMarkdown(createEditorFromText(specs), transformers)).toBe(
        '``a( b` </span> == )``'
      );
    }
    expectStyledRoundTrip(specs);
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
    [['strikethrough'], ['bold'], false],
    [['bold', 'italic'], ['bold', 'italic'], true],
    [['italic'], ['italic', 'strikethrough'], true],
  ] satisfies [TextFormatType[], TextFormatType[], boolean][])(
    'preserves %j on code and the surrounding text',
    (emphasis, tailFormats, shared) => {
      expect.hasAssertions();
      const leading: TextSpec[] = shared
        ? [{ formats: emphasis, text: 'prefix ' }]
        : [];
      expectStyledRoundTrip([
        ...leading,
        { formats: ['code', ...emphasis], text: 'a' },
        {
          formats: ['code', 'highlight', ...(shared ? tailFormats : [])],
          text: 'b',
        },
        { formats: tailFormats, text: shared ? ' c' : 'c' },
        { formats: [...tailFormats, 'code'], text: 'd' },
      ]);
    }
  );

  it.each([
    { highlight: true, style: '', emphasis: 'bold', word: 'prefix' },
    {
      highlight: true,
      style:
        'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
      emphasis: 'italic',
      word: 'x&#32;y',
    },
    {
      highlight: false,
      style: 'color: var(--md-text-purple);',
      emphasis: 'strikethrough',
      word: 'suffix',
    },
  ] as const)(
    'preserves whitespace at a shared $emphasis code boundary ($style)',
    ({ highlight, style, emphasis, word }) => {
      expect.hasAssertions();
      const formats: TextFormatType[] = highlight
        ? [emphasis, 'highlight']
        : [emphasis];
      const marked: TextSpec = {
        formats: ['code', emphasis],
        style: 'color: var(--md-text-green);',
        text: 'foo',
      };
      const code: TextSpec = { formats: ['code'], text: 'bar' };
      expectStyledRoundTrip([
        { formats, style, text: `${word} ` },
        marked,
        code,
      ]);
      expectStyledRoundTrip([
        code,
        marked,
        { formats, style, text: ` ${word}` },
      ]);
    }
  );

  it.each([
    ['', 'bold'],
    ['background-color: var(--md-highlight-blue);', 'italic'],
    ['color: var(--md-text-red);', 'strikethrough'],
  ] as const)(
    'preserves a highlight across code and plain text (%s, %s)',
    (style, emphasis) => {
      expect.hasAssertions();
      expectStyledRoundTrip([
        { formats: ['code', emphasis], text: 'a' },
        { formats: ['code', 'highlight'], style, text: 'b' },
        { formats: ['highlight'], text: 'c' },
      ]);
      expectStyledRoundTrip([
        { formats: ['highlight'], text: 'a' },
        { formats: ['code', 'highlight'], style, text: 'b' },
        { formats: ['code', emphasis], text: 'c' },
      ]);
      expectStyledRoundTrip([
        { formats: [emphasis, 'highlight'], style, text: 'prefix ' },
        { formats: ['code', emphasis, 'highlight'], text: 'foo' },
        { formats: ['code', emphasis], text: 'bar' },
      ]);
      expectStyledRoundTrip([
        { formats: ['code', emphasis], text: 'foo' },
        { formats: ['code', emphasis, 'highlight'], text: 'bar' },
        { formats: [emphasis, 'highlight'], style, text: ' x&#32;y' },
      ]);
      expectStyledRoundTrip([
        { formats: [emphasis, 'highlight'], style, text: 'pre' },
        { formats: ['code', 'highlight', 'underline'], text: ' x=y ' },
        { formats: ['highlight'], style, text: 'end' },
      ]);
      expectStyledRoundTrip([
        { formats: ['highlight'], style, text: ' ' },
        { formats: ['code', 'highlight'], text: 'foo' },
        { formats: ['highlight'], style, text: ' x&#32;y ' },
      ]);
    }
  );

  it.each([
    ['', 'yellow'],
    ['background-color: var(--md-highlight-blue);', 'blue'],
    [
      'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
      'red text and blue highlight',
    ],
  ])('preserves literal text at a code boundary (%s, %s)', (style) => {
    expect.hasAssertions();
    const code: TextSpec = {
      formats: ['code', 'highlight'],
      style,
      text: 'cd',
    };
    for (const text of ['a*', 'a`', 'a\\\\', 'x\u00a0', '\u00a0x']) {
      const plain: TextSpec = { formats: ['highlight'], style, text };
      expectStyledRoundTrip([plain, code]);
      expectStyledRoundTrip([code, plain]);
    }
    for (const format of ['italic', 'strikethrough'] as const) {
      const plain: TextSpec = {
        formats: [format, 'highlight'],
        style,
        text: 'x',
      };
      expectStyledRoundTrip([plain, code]);
      expectStyledRoundTrip([code, plain]);
    }
  });

  it('keeps adjacent highlight colors on both sides of split code', () => {
    expect.hasAssertions();
    const redBlue =
      'color: var(--md-text-red);background-color: var(--md-highlight-blue);';
    const purpleGreen =
      'color: var(--md-text-purple);background-color: var(--md-highlight-green);';
    expectStyledRoundTrip([
      { formats: ['bold', 'highlight'], style: redBlue, text: 'pre ' },
      { formats: ['bold', 'code', 'highlight'], style: redBlue, text: 'abc' },
      {
        formats: ['bold', 'code', 'highlight'],
        style: purpleGreen,
        text: 'def',
      },
      { formats: ['bold', 'highlight'], style: purpleGreen, text: ' end' },
    ]);
  });

  it.each([
    'background-color: var(--md-highlight-blue);',
    'color: var(--md-text-red);',
  ])('preserves a recolored space inside highlighted code (%s)', (style) => {
    expect.hasAssertions();
    expectStyledRoundTrip([
      { formats: ['code', 'highlight'], text: 'a' },
      { formats: ['code', 'highlight'], style, text: ' ' },
      { formats: ['code', 'highlight'], text: 'bc' },
      { formats: ['highlight'], text: 'd' },
    ]);
  });

  it('preserves backslash pairs in the unhighlighted bold neighbor', () => {
    expect.hasAssertions();
    expectStyledRoundTrip([
      { formats: ['highlight'], text: 'x' },
      { formats: ['code', 'bold', 'highlight'], text: 'b' },
      { formats: ['bold'], text: 'a\\\\' },
    ]);
  });

  it.each(['\u2028', '\u2029'])(
    'preserves Unicode separators inside plain text and native code (%s)',
    (separator) => {
      expect.hasAssertions();
      expectStyledRoundTrip([
        { formats: ['bold'], text: `x${separator}y` },
        { formats: ['code', 'highlight'], text: `a${separator}b` },
        { formats: ['highlight'], text: `c${separator}d` },
      ]);
    }
  );

  it('preserves a whitespace-only paragraph with highlighted code', () => {
    expect.hasAssertions();
    expectStyledRoundTrip([{ formats: ['code', 'highlight'], text: '  ' }]);
  });

  it.each(['b', '[x', 'x]', '[x](other)', 'a\u2028b'])(
    'preserves linked code %j and the emphasis around it',
    (payload) => {
      const url = 'https://example.com';
      const style = 'background-color: var(--md-highlight-blue);';
      const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
      editor.update(
        () => {
          const code = $createTextNode('code')
            .toggleFormat('code')
            .toggleFormat('bold');
          const link = $createLinkNode(url).append(
            $createTextNode('a*').toggleFormat('italic'),
            $createTextNode(payload)
              .toggleFormat('code')
              .toggleFormat('highlight')
              .setStyle(style)
          );
          $getRoot().append(
            $createParagraphNode().append(
              code,
              link,
              $createTextNode('after').toggleFormat('italic')
            )
          );
        },
        { discrete: true }
      );

      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
      ]) {
        const markdown = exportMarkdown(editor, transformers);
        expect(markdown).toMatch(/\*after\*$/);
        for (const importer of [transformers, ALL_TRANSFORMERS]) {
          const restored = importMarkdown(markdown, importer);
          expect(readTextSpecs(restored), markdown).toEqual([
            { formats: ['bold', 'code'], text: 'code' },
            { formats: ['italic'], text: 'a*' },
            { formats: ['code'], text: payload },
            { formats: ['italic'], text: 'after' },
          ]);
          expect(
            restored.read(() =>
              $getRoot()
                .getAllTextNodes()
                .map((node) => {
                  const parent = node.getParent();
                  return [
                    $isLinkNode(parent) ? parent.getURL() : null,
                    node.getStyle(),
                  ];
                })
            )
          ).toEqual([
            [null, ''],
            [url, ''],
            [url, ''],
            [null, ''],
          ]);
        }
      }
    }
  );

  it.each(['adjacent', 'link', 'tab', 'line break'] as const)(
    'keeps native code and plain-text formats across a %s boundary',
    (boundary) => {
      const style =
        'color: var(--md-text-red);background-color: var(--md-highlight-blue);';
      const url = 'https://example.com';
      const edge = () => {
        if (boundary === 'link')
          return $createLinkNode(url).append($createTextNode('link'));
        if (boundary === 'tab') return $createTabNode();
        if (boundary === 'line break') return $createLineBreakNode();
        return $createTextNode('');
      };
      const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
      editor.update(
        () => {
          $getRoot().append(
            $createParagraphNode().append(
              $createTextNode('left*\\\\')
                .toggleFormat('bold')
                .toggleFormat('highlight')
                .setStyle(style),
              edge(),
              $createTextNode('b').toggleFormat('code').toggleFormat('bold'),
              $createTextNode('`==')
                .toggleFormat('code')
                .toggleFormat('italic')
                .toggleFormat('highlight')
                .setStyle(style),
              $createTextNode('c\\')
                .toggleFormat('code')
                .toggleFormat('strikethrough'),
              edge(),
              $createTextNode('right`\\\\')
                .toggleFormat('strikethrough')
                .toggleFormat('highlight')
            )
          );
        },
        { discrete: true }
      );

      const read = (
        source: typeof editor,
        expected = false,
        external = false
      ) =>
        source.read(() => ({
          text: $getRoot().getTextContent(),
          characters: $getRoot()
            .getAllTextNodes()
            .flatMap((node) =>
              Array.from(node.getTextContent(), (text) => {
                const parent = node.getParent();
                const code = expected && node.hasFormat('code');
                return {
                  text,
                  formats:
                    node.getFormat() === 0
                      ? []
                      : (
                          [
                            'bold',
                            'code',
                            'highlight',
                            'italic',
                            'strikethrough',
                          ] as const
                        ).filter(
                          (format) =>
                            node.hasFormat(format) &&
                            (!code || isNativeCodeFormat(format))
                        ),
                  style: code || external ? '' : node.getStyle(),
                  url: $isLinkNode(parent) ? parent.getURL() : undefined,
                };
              })
            ),
        }));

      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
        ALL_TRANSFORMERS,
      ]) {
        const markdown = exportMarkdown(editor, transformers);
        expect(markdown).not.toContain('\uFDD0');
        const expected = read(
          editor,
          true,
          transformers === EXTERNAL_TRANSFORMERS
        );
        for (const importer of [transformers, ALL_TRANSFORMERS]) {
          expect(read(importMarkdown(markdown, importer)), markdown).toEqual(
            expected
          );
        }
      }
    }
  );

  it.each(['two spaces  ', 'one slash\\'])(
    'uses a standard hard break after native code ending in %j',
    (payload) => {
      const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
      editor.update(
        () => {
          $getRoot().append(
            $createParagraphNode().append(
              $createTextNode(payload)
                .setFormat('code')
                .toggleFormat('highlight'),
              $createLineBreakNode(),
              $createTextNode('next')
            )
          );
        },
        { discrete: true }
      );
      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
        ALL_TRANSFORMERS,
      ]) {
        const markdown = exportMarkdown(editor, transformers);
        expect(markdown).toBe('`' + payload + '`  \nnext');
        for (const importer of [transformers, ALL_TRANSFORMERS]) {
          const restored = importMarkdown(markdown, importer);
          expect(restored.read(() => $getRoot().getTextContent())).toBe(
            `${payload}\nnext`
          );
          expect(readTextSpecs(restored)).toEqual([
            { formats: ['code'], text: payload },
            { formats: [], text: 'next' },
          ]);
        }
      }
    }
  );

  it('uses the same bytes as ordinary Markdown when code has no additional styles', () => {
    const markdown = '**before** `code` *after*';
    const specs: TextSpec[] = [
      { formats: ['bold'], text: 'before' },
      { formats: [], text: ' ' },
      { formats: ['code'], text: 'code' },
      { formats: [], text: ' ' },
      { formats: ['italic'], text: 'after' },
    ];
    const editor = createEditorFromText(specs);
    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
    ]) {
      expect(exportMarkdown(editor, transformers)).toBe(markdown);
    }
    expectStyledRoundTrip(specs);
  });

  it.each([
    ['bold', '**'],
    ['italic', '*'],
    ['strikethrough', '~~'],
  ] as const)(
    'keeps the native %s delimiter across an inline-code boundary',
    (format, tag) => {
      for (const codeFirst of [false, true]) {
        const plain: TextSpec = { formats: [format], text: 'plain' };
        const code: TextSpec = { formats: ['code', format], text: 'code' };
        const specs = codeFirst ? [code, plain] : [plain, code];
        const markdown =
          tag + (codeFirst ? '`code`plain' : 'plain`code`') + tag;
        for (const transformers of [
          INTERNAL_TRANSFORMERS,
          EXTERNAL_TRANSFORMERS,
          ALL_TRANSFORMERS,
        ]) {
          expect(
            exportMarkdown(createEditorFromText(specs), transformers)
          ).toBe(markdown);
        }
        expectStyledRoundTrip(specs);
      }
    }
  );

  it('drops code color, highlight and HTML-backed marks while preserving native emphasis', () => {
    const specs: TextSpec[] = [
      {
        formats: ['bold', 'code', 'highlight', 'underline', 'subscript'],
        style:
          'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
        text: 'first',
      },
      { formats: [], text: ' and ' },
      { formats: ['code', 'italic', 'superscript'], text: 'second' },
    ];
    const editor = createEditorFromText(specs);
    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
    ]) {
      expect(exportMarkdown(editor, transformers)).toBe(
        '**`first`** and *`second`*'
      );
    }
    expectStyledRoundTrip(specs);
  });

  it.each(['plain', ' plain', 'plain*', 'plain\\\\'])(
    'keeps bold and italic on a colored highlight beside code (%j)',
    (text) => {
      const plain: TextSpec = {
        formats: ['bold', 'italic', 'highlight'],
        style:
          'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
        text,
      };
      const code: TextSpec = { formats: ['bold', 'code'], text: 'code' };
      expectStyledRoundTrip([plain, code]);
      expectStyledRoundTrip([code, plain]);
    }
  );

  it('keeps adjacent differently emphasized highlights separate from code', () => {
    const specs: TextSpec[] = [
      {
        formats: ['bold', 'highlight'],
        style: 'background-color: var(--md-highlight-blue);',
        text: 'first',
      },
      {
        formats: ['bold', 'italic', 'highlight'],
        style: 'color: var(--md-text-red);',
        text: ' second*',
      },
      { formats: ['bold', 'code'], text: '**' },
    ];
    expectStyledRoundTrip(specs);
    expectStyledRoundTrip(specs.toReversed());
    for (const order of [specs, specs.toReversed()]) {
      const markdown = exportMarkdown(
        createEditorFromText(order),
        INTERNAL_TRANSFORMERS
      );
      expect(markdown).not.toContain('====');
      expect(markdown).not.toContain('data-highlight="yellow"');
    }
  });

  it.each([' plain', 'a&#61;b'])(
    'round-trips a yellow highlight beside literal emphasis in code (%j)',
    (text) => {
      expectStyledRoundTrip([
        { formats: ['code', 'italic'], text: '**' },
        { formats: ['bold', 'highlight'], text },
      ]);
    }
  );

  it('preserves literal HTML emphasis tags inside color and highlight wrappers', () => {
    const specs: TextSpec[] = [
      {
        formats: ['highlight'],
        style:
          'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
        text: '<strong><em><s>typed</s></em></strong>',
      },
    ];
    expect(
      exportMarkdown(createEditorFromText(specs), INTERNAL_TRANSFORMERS)
    ).toContain('&#60;strong>');
    expectStyledRoundTrip(specs);
  });

  it('keeps the native boundary between italic code and bold struck text', () => {
    const specs: TextSpec[] = [
      { formats: ['code', 'italic'], text: '**' },
      { formats: ['bold', 'strikethrough'], text: 'plain' },
    ];
    expect(
      exportMarkdown(createEditorFromText(specs), INTERNAL_TRANSFORMERS)
    ).toBe('*`**`***~~plain~~**');
    expectStyledRoundTrip(specs);
  });

  it.each([
    ['bold', '**'],
    ['italic', '*'],
    ['strikethrough', '~~'],
  ] as const)(
    'ignores literal %s punctuation in code within a shared emphasis run',
    (format, text) => {
      const ordinary = (text: string): TextSpec => ({
        formats: [format, 'highlight'],
        style: 'background-color: var(--md-highlight-blue);',
        text,
      });
      expectStyledRoundTrip([
        ordinary('before'),
        { formats: ['code', format, 'highlight'], text },
        ordinary('after'),
      ]);
    }
  );

  it.each(['x\\\\', 'x  '])(
    'keeps literal trailing characters before a line break (%j)',
    (text) => {
      const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
      editor.update(
        () => {
          $getRoot().append(
            $createParagraphNode().append(
              $createTextNode('code')
                .toggleFormat('code')
                .toggleFormat('highlight'),
              $createTextNode(text).toggleFormat('bold'),
              $createLineBreakNode(),
              $createTextNode('after').toggleFormat('italic')
            )
          );
        },
        { discrete: true }
      );

      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
      ]) {
        const markdown = exportMarkdown(editor, transformers);
        expect(markdown).toMatch(/\*after\*$/);
        for (const importer of [transformers, ALL_TRANSFORMERS]) {
          const restored = importMarkdown(markdown, importer);
          expect(
            restored.read(() => $getRoot().getTextContent()),
            markdown
          ).toBe(`code${text}\nafter`);
          expect(readTextSpecs(restored), markdown).toEqual([
            { formats: ['code'], text: 'code' },
            { formats: ['bold'], text },
            { formats: ['italic'], text: 'after' },
          ]);
        }
      }
    }
  );

  it('round-trips a partial selection across a highlighted code boundary', () => {
    const style =
      'color: var(--md-text-red);background-color: var(--md-highlight-blue);';
    const editor = createEditorFromText([
      { formats: ['italic', 'highlight'], style, text: 'skip a*\u00a0' },
      { formats: ['code', 'highlight'], style, text: 'b`\\rest' },
    ]);
    editor.update(
      () => {
        const [plain, code] = $getRoot().getAllTextNodes();
        plain.select(5).focus.set(code.getKey(), 3, 'text');
      },
      { discrete: true }
    );
    for (const transformers of [INTERNAL_TRANSFORMERS, EXTERNAL_TRANSFORMERS]) {
      const markdown = editor.read(() =>
        $convertSelectionToMarkdownString(transformers, $getSelection())
      );
      const pasted = importMarkdown(markdown, ALL_TRANSFORMERS);
      expect(readTextSpecs(pasted), markdown).toEqual([
        { formats: ['italic', 'highlight'], text: 'a*\u00a0' },
        { formats: ['code'], text: 'b`\\' },
      ]);
      const expected = transformers === INTERNAL_TRANSFORMERS ? style : '';
      expect(
        pasted.read(() =>
          $getRoot()
            .getAllTextNodes()
            .map((node) => node.getStyle())
        )
      ).toEqual([expected, '']);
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

  it.each(['', 'background-color: var(--md-highlight-blue);'])(
    'preserves a plain backslash directly before highlighted code (%s)',
    (style) => {
      expect.hasAssertions();
      expectStyledRoundTrip([
        { formats: [], text: 'pre\\' },
        { formats: ['code', 'highlight'], style, text: 'foo' },
        { formats: ['code'], text: 'bar' },
      ]);
    }
  );

  it('keeps an escaped highlight opener literal', () => {
    const editor = importMarkdown(String.raw`pre\==foo==`, ALL_TRANSFORMERS);
    expect(readTextSpecs(editor)).toEqual([
      { formats: [], text: 'pre==foo==' },
    ]);
  });

  it.each(['plain', 'b==c'])(
    'writes only native code for yellow highlighted code %s',
    (text) => {
      const specs: TextSpec[] = [{ formats: ['code', 'highlight'], text }];
      const editor = createEditorFromText(specs);
      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
        ALL_TRANSFORMERS,
      ]) {
        expect(exportMarkdown(editor, transformers)).toBe('`' + text + '`');
      }
      expectStyledRoundTrip(specs);
    }
  );

  it('skips highlight delimiter candidates inside inline code', () => {
    for (const transformers of [
      INTERNAL_TRANSFORMERS,
      EXTERNAL_TRANSFORMERS,
      ALL_TRANSFORMERS,
    ]) {
      expect(
        readTextSpecs(importMarkdown('==a `b==c` d==', transformers))
      ).toEqual([
        { formats: ['highlight'], text: 'a ' },
        { formats: ['code', 'highlight'], text: 'b==c' },
        { formats: ['highlight'], text: ' d' },
      ]);
    }
  });

  it.each(['', 'background-color: var(--md-highlight-blue);'])(
    'round-trips a highlighted code slice ending in a backslash (%s)',
    (style) => {
      expect.hasAssertions();
      expectStyledRoundTrip([
        { formats: ['code'], text: 'pre' },
        { formats: ['code', 'highlight'], style, text: 'foo \\' },
        { formats: ['code'], text: 'post' },
      ]);
    }
  );

  it.each([
    { highlight: true, style: '' },
    { highlight: true, style: 'background-color: var(--md-highlight-blue);' },
    { highlight: false, style: 'color: var(--md-text-red);' },
    {
      highlight: true,
      style:
        'color: var(--md-text-red);background-color: var(--md-highlight-blue);',
    },
  ])(
    'round-trips generated splits in code with highlight $highlight and style $style',
    ({ highlight, style }) => {
      const characters = ['a', '\\', '`', '=', '&', '#', ';', ' '];
      const splits = [
        ['pre\\', 'foo', 'post'],
        ['pre', 'foo \\\\', 'post'],
        ['x&#61;', '&amp; b==c', '&#92;'],
        ['pre', '</code></span></mark>', 'post'],
        ...characters.flatMap((left) =>
          characters.map((right) => [
            `a${left}`,
            `${right}${left}`,
            `${left}${right}b`,
          ])
        ),
      ];

      const formats: TextFormatType[] = highlight
        ? ['code', 'highlight']
        : ['code'];
      const cases: TextSpec[][] = splits.map(([before, slice, after]) => [
        { formats: ['code'], text: before },
        { formats, style, text: slice },
        { formats: ['code'], text: after },
      ]);
      for (const prefix of ['pre', 'pre\\']) {
        cases.push(
          [
            { formats: ['code'], text: prefix },
            { formats, style, text: 'foo' },
          ],
          [
            { formats: ['code'], text: prefix },
            { formats: [...formats, 'bold'], style, text: 'foo' },
            { formats: [], text: ' then text' },
          ]
        );
      }
      for (const [index, [before, slice, after]] of splits.entries()) {
        const extraFormats = ['bold', 'italic', 'strikethrough'] as const;
        const firstFormat = extraFormats[index % extraFormats.length];
        const lastFormat = extraFormats[(index + 1) % extraFormats.length];
        const first: TextSpec = {
          formats: ['code', firstFormat],
          text: before,
        };
        const styled: TextSpec = {
          formats: [...formats, lastFormat],
          style,
          text: slice,
        };
        const last: TextSpec = { formats: ['code', lastFormat], text: after };
        const tail: TextSpec = { formats: [], text: ' then text' };
        cases.push(
          [first, styled, tail],
          [styled, last, tail],
          [first, styled, last],
          [first, styled, { formats: [lastFormat], text: 'tail' }]
        );
      }

      const trackedFormats: TextFormatType[] = [
        'bold',
        'code',
        'highlight',
        'italic',
        'strikethrough',
      ];
      for (const specs of cases) {
        const editor = createEditorFromText(specs);
        for (const [mode, transformers] of [
          ['internal', INTERNAL_TRANSFORMERS],
          ['external', EXTERNAL_TRANSFORMERS],
        ] as const) {
          const markdown = exportMarkdown(editor, transformers);
          const reloaded = importMarkdown(markdown, ALL_TRANSFORMERS);
          const actual = reloaded.read(() =>
            $getRoot()
              .getAllTextNodes()
              .flatMap((node) =>
                Array.from(node.getTextContent(), (character) => ({
                  character,
                  formats: trackedFormats.filter((format) =>
                    node.hasFormat(format)
                  ),
                  style: node.getStyle(),
                }))
              )
          );
          const expected = markdownSpecs(specs, mode === 'external').flatMap(
            ({ text, formats, style }) =>
              Array.from(text, (character) => ({
                character,
                formats: trackedFormats.filter((format) =>
                  formats.includes(format)
                ),
                style: mode === 'internal' ? (style ?? '') : '',
              }))
          );
          expect(
            actual,
            `${mode} ${JSON.stringify(specs)} → ${markdown}`
          ).toEqual(expected);
        }
      }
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

  it.each(['x\\ny', 'x<br>y', 'x|y', 'x\\\\|y'])(
    'preserves %j as literal inline code in a table cell',
    (text) => {
      const editor = importMarkdown(
        '| `code` | neighbor |\n| --- | --- |',
        ALL_TRANSFORMERS
      );
      editor.update(
        () => {
          $getRoot()
            .getAllTextNodes()[0]
            .setTextContent(text)
            .toggleFormat('highlight');
        },
        { discrete: true }
      );
      for (const transformers of [
        INTERNAL_TRANSFORMERS,
        EXTERNAL_TRANSFORMERS,
      ]) {
        const markdown = exportMarkdown(editor, transformers);
        for (const importer of [transformers, ALL_TRANSFORMERS]) {
          expect(readTextSpecs(importMarkdown(markdown, importer))).toEqual([
            { formats: ['code'], text },
            { formats: [], text: 'neighbor' },
          ]);
        }
      }
    }
  );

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
        text: 'before b`c after',
      },
    ]);
    editor.update(() => $getRoot().getAllTextNodes()[0].select(7, 10), {
      discrete: true,
    });
    const copy = editor.read(() =>
      $convertSelectionToMarkdownString(INTERNAL_TRANSFORMERS, $getSelection())
    );
    expect(copy).toBe('``b`c``');
    const pasted = importMarkdown(copy, ALL_TRANSFORMERS);
    expect(readTextSpecs(pasted)).toEqual([{ formats: ['code'], text: 'b`c' }]);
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
