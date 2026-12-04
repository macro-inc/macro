import { createHeadlessEditor } from '@lexical/headless';
import {
  $convertFromMarkdownString,
  $convertSelectionToMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  $getSelection,
  type TextFormatType,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { SupportedNodeTypes } from '../node-list';
import {
  ALL_TRANSFORMERS,
  EXTERNAL_TRANSFORMERS,
  INTERNAL_TRANSFORMERS,
} from '../transformers';
import { readTextColors, textColorsStyle } from '../utils/text-color';

type TextSpec = {
  formats: TextFormatType[];
  text: string;
  style?: string;
};

function createEditorFromText(specs: TextSpec[]) {
  const editor = createHeadlessEditor({ nodes: [...SupportedNodeTypes] });
  editor.update(
    () => {
      const paragraph = $createParagraphNode();
      for (const { formats, text, style } of specs) {
        const textNode = $createTextNode(text);
        for (const format of formats) {
          textNode.toggleFormat(format);
        }
        textNode.setStyle(style ?? '');
        paragraph.append(textNode);
      }
      $getRoot().append(paragraph);
    },
    { discrete: true }
  );
  return editor;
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
          'italic',
          'underline',
          'superscript',
          'subscript',
        ].filter((format): format is TextFormatType => node.hasFormat(format)),
        text: node.getTextContent(),
      }))
  );
}

function readTextStyles(editor: ReturnType<typeof createHeadlessEditor>) {
  return editor.getEditorState().read(() =>
    $getRoot()
      .getAllTextNodes()
      .map((node) => ({
        bold: node.hasFormat('bold'),
        style: node.getStyle(),
        text: node.getTextContent(),
        underline: node.hasFormat('underline'),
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

describe('text color Markdown transformers', () => {
  const RED = 'color: var(--md-text-red);';
  const BLUE_ON_YELLOW =
    'color: var(--md-text-blue);background-color: var(--md-bg-yellow);';

  it('writes palette colors inside Markdown delimiters and reads them back', () => {
    const editor = createEditorFromText([
      { formats: ['bold'], style: RED, text: 'red bold' },
      { formats: [], text: ' plain ' },
      {
        formats: ['underline'],
        style: textColorsStyle({ background: 'yellow', text: 'blue' }),
        text: 'marked',
      },
    ]);
    const serialized = exportMarkdown(editor, INTERNAL_TRANSFORMERS);

    expect(serialized).toBe(
      '**<span color="red">red bold</span>** plain <span color="blue" background="yellow"><u>marked</u></span>'
    );
    expect(
      readTextStyles(importMarkdown(serialized, ALL_TRANSFORMERS))
    ).toEqual([
      { bold: true, style: RED, text: 'red bold', underline: false },
      { bold: false, style: '', text: ' plain ', underline: false },
      {
        bold: false,
        style: BLUE_ON_YELLOW,
        text: 'marked',
        underline: true,
      },
    ]);
  });

  it('keeps colors on inline code and leaves colored whitespace plain', () => {
    const editor = createEditorFromText([
      { formats: ['code'], style: RED, text: 'npm i' },
      { formats: [], style: RED, text: ' ' },
      { formats: ['bold', 'code'], style: RED, text: 'run' },
    ]);
    const serialized = exportMarkdown(editor, INTERNAL_TRANSFORMERS);

    expect(serialized).toBe(
      '<span color="red">`npm i`</span> **<span color="red">`run`</span>**'
    );
    expect(
      readTextStyles(importMarkdown(serialized, ALL_TRANSFORMERS))
    ).toEqual([
      { bold: false, style: RED, text: 'npm i', underline: false },
      { bold: false, style: '', text: ' ', underline: false },
      { bold: true, style: RED, text: 'run', underline: false },
    ]);
  });

  it('keeps escaped delimiters inside the color span', () => {
    const editor = createEditorFromText([
      { formats: [], style: RED, text: 'wow*' },
      { formats: ['bold'], style: RED, text: 'a_' },
    ]);
    const serialized = exportMarkdown(editor, INTERNAL_TRANSFORMERS);

    expect(serialized).toBe(
      '<span color="red">wow\\*</span>**<span color="red">a\\_</span>**'
    );
    expect(readTextStyles(importMarkdown(serialized, ALL_TRANSFORMERS))).toEqual(
      [
        { bold: false, style: RED, text: 'wow*', underline: false },
        { bold: true, style: RED, text: 'a_', underline: false },
      ]
    );
  });

  it('drops colors from external Markdown and keeps the text', () => {
    const editor = createEditorFromText([
      { formats: ['underline'], style: RED, text: 'red' },
      { formats: [], style: RED, text: ' plain' },
    ]);

    expect(exportMarkdown(editor, EXTERNAL_TRANSFORMERS)).toBe(
      '<u>red</u> plain'
    );
  });

  it('keeps spans without palette colors as literal text', () => {
    const markdown =
      '<span color="teal">a</span> <span style="color: red">b</span>';
    const editor = importMarkdown(markdown, ALL_TRANSFORMERS);

    expect(readTextStyles(editor)).toEqual([
      { bold: false, style: '', text: markdown, underline: false },
    ]);
  });

  it('reads only palette colors from a saved style', () => {
    expect(
      readTextColors(
        'font-size: 40px; color: var(--md-text-red); background-image: url(https://x.test/a); background-color: var(--md-bg-teal);'
      )
    ).toEqual({ text: 'red' });
  });

  it('round-trips colors inside internal table cells', () => {
    const markdown =
      '<m-table><m-table-row><m-table-cell><span background="green">done</span></m-table-cell></m-table-row></m-table>';
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);

    expect(readTextStyles(editor)).toEqual([
      {
        bold: false,
        style: 'background-color: var(--md-bg-green);',
        text: 'done',
        underline: false,
      },
    ]);
    expect(exportMarkdown(editor, INTERNAL_TRANSFORMERS)).toBe(markdown);
  });
});
