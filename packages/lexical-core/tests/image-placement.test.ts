import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import { $getRoot, createEditor } from 'lexical';
import { describe, expect, it } from 'vitest';
import { SupportedNodeTypes } from '../node-list';
import {
  $isImageNode,
  type ImageNode,
  type SerializedImageNode,
} from '../nodes/ImageNode';
import { EXTERNAL_TRANSFORMERS, INTERNAL_TRANSFORMERS } from '../transformers';

function newEditor() {
  return createEditor({
    nodes: SupportedNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
}

function importMarkdown(markdown: string, transformers: Transformer[]) {
  const editor = newEditor();
  editor.update(() => $convertFromMarkdownString(markdown, transformers), {
    discrete: true,
  });
  return editor;
}

function readImage<T>(
  editor: ReturnType<typeof newEditor>,
  read: (image: ImageNode) => T
): T {
  return editor.getEditorState().read(() => {
    const image = $getRoot().getChildren().find($isImageNode);
    if (!image) throw new Error('no image');
    return read(image);
  });
}

const uploaded = (extra: string) =>
  `<m-image>{"url":"https://example.com/a.png","alt":"A chart","srcType":"sfs","id":"a","width":800,"height":600,"scale":1${extra}}</m-image>`;

describe('image alignment and crop', () => {
  it('round-trips alignment and crop through stored Markdown', () => {
    const markdown = uploaded(
      ',"align":"right","crop":{"x":0.1,"y":0.2,"width":0.5,"height":0.4}'
    );
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);

    expect(
      readImage(editor, (image) => ({
        align: image.getAlign(),
        crop: image.getCrop(),
      }))
    ).toEqual({
      align: 'right',
      crop: { x: 0.1, y: 0.2, width: 0.5, height: 0.4 },
    });
    expect(
      editor
        .getEditorState()
        .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS))
    ).toBe(markdown);
  });

  it('keeps a centered, uncropped image byte-identical', () => {
    const markdown = uploaded('');
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
    expect(
      editor
        .getEditorState()
        .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS))
    ).toBe(markdown);
  });

  it('drops alignment and crop from external Markdown', () => {
    const editor = importMarkdown(
      uploaded(',"align":"left","crop":{"x":0,"y":0,"width":0.5,"height":1}'),
      INTERNAL_TRANSFORMERS
    );
    expect(
      editor
        .getEditorState()
        .read(() => $convertToMarkdownString(EXTERNAL_TRANSFORMERS))
    ).toBe('![A chart](https://example.com/a.png)');
  });

  it('stores a placed or resized URL image as m-image so it survives reload', () => {
    const editor = importMarkdown(
      '![](https://example.com/b.png)',
      INTERNAL_TRANSFORMERS
    );
    editor.update(
      () => {
        const image = $getRoot().getChildren().find($isImageNode);
        image?.setAlign('left').setScale(0.5);
      },
      { discrete: true }
    );
    const markdown = editor
      .getEditorState()
      .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS));
    expect(markdown).toContain('"align":"left"');
    expect(markdown).toContain('"scale":0.5');

    const reloaded = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
    expect(
      readImage(reloaded, (image) => [image.getAlign(), image.getScale()])
    ).toEqual(['left', 0.5]);
  });

  it('round-trips alt text, keeping a plain image plain', () => {
    const editor = importMarkdown(
      '![](https://example.com/b.png)',
      INTERNAL_TRANSFORMERS
    );
    const exportWithAlt = (alt: string) => {
      editor.update(
        () => {
          $getRoot().getChildren().find($isImageNode)?.setAlt(alt);
        },
        { discrete: true }
      );
      return editor
        .getEditorState()
        .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS));
    };
    expect(exportWithAlt('A labelled cat')).toBe(
      '![A labelled cat](https://example.com/b.png)'
    );

    // `![alt]` can't hold brackets, so the image keeps its full form.
    const markdown = exportWithAlt('Revenue [USD] 2025');
    expect(
      readImage(importMarkdown(markdown, INTERNAL_TRANSFORMERS), (image) =>
        image.getAlt()
      )
    ).toBe('Revenue [USD] 2025');

    // Pasted line and paragraph separators stay in a one-line tag.
    const separated = 'Revenue\u2028[USD]\u20292025';
    expect(
      readImage(
        importMarkdown(exportWithAlt(separated), INTERNAL_TRANSFORMERS),
        (image) => image.getAlt()
      )
    ).toBe(separated);
  });

  it('keeps an explicit center apart from the default placement', () => {
    const markdown = uploaded(',"align":"center"');
    const editor = importMarkdown(markdown, INTERNAL_TRANSFORMERS);
    expect(readImage(editor, (image) => image.getAlign())).toBe('center');
    expect(
      editor
        .getEditorState()
        .read(() => $convertToMarkdownString(INTERNAL_TRANSFORMERS))
    ).toBe(markdown);
  });

  it('ignores malformed or whole-image crops and unknown alignment', () => {
    const editor = importMarkdown(
      uploaded(',"align":"middle","crop":{"x":0,"y":0,"width":1,"height":1}'),
      INTERNAL_TRANSFORMERS
    );
    expect(
      readImage(editor, (image) => [image.getAlign(), image.getCrop()])
    ).toEqual([undefined, undefined]);
  });

  it('applies alignment and crop from JSON and clears them on null', () => {
    const editor = importMarkdown(uploaded(''), INTERNAL_TRANSFORMERS);
    const crop = { x: 0.25, y: 0, width: 0.5, height: 1 };
    editor.update(
      () => {
        const image = $getRoot().getChildren().find($isImageNode);
        if (!image) return;
        const json = image.exportJSON();
        image.updateFromJSON({ ...json, align: 'right', crop });
      },
      { discrete: true }
    );
    expect(
      readImage(editor, (image) => [image.getAlign(), image.getCrop()])
    ).toEqual(['right', crop]);

    editor.update(
      () => {
        const image = $getRoot().getChildren().find($isImageNode);
        if (!image) return;
        // Loro hands back a cleared field as null.
        const cleared: SerializedImageNode = {
          ...image.exportJSON(),
          align: null,
          crop: null,
        };
        image.updateFromJSON(cleared);
      },
      { discrete: true }
    );
    expect(
      readImage(editor, (image) => [image.getAlign(), image.getCrop()])
    ).toEqual([undefined, undefined]);
  });
});
