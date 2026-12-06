import {
  $convertFromMarkdownString,
  $convertToMarkdownString,
  type Transformer,
} from '@lexical/markdown';
import { $isHeadingNode } from '@lexical/rich-text';
import { $getRoot, createEditor } from 'lexical';
import { describe, expect, it } from 'vitest';
import { SupportedNodeTypes } from '../node-list';
import { EXTERNAL_TRANSFORMERS, INTERNAL_TRANSFORMERS } from '../transformers';

// Heading 4 is a slash command and a block type, so a document holding one
// must store it as `####` and read it back as the same heading.

function roundTrip(markdown: string, transformers: Transformer[]) {
  const editor = createEditor({
    nodes: SupportedNodeTypes,
    onError: (error) => {
      throw error;
    },
  });
  editor.update(() => $convertFromMarkdownString(markdown, transformers), {
    discrete: true,
  });
  return editor.read(() => {
    const first = $getRoot().getFirstChild();
    return {
      tag: $isHeadingNode(first) ? first.getTag() : undefined,
      markdown: $convertToMarkdownString(transformers),
    };
  });
}

describe('heading 4 markdown', () => {
  it.each([
    ['internal', INTERNAL_TRANSFORMERS],
    ['external', EXTERNAL_TRANSFORMERS],
  ])('round-trips through %s markdown', (_, transformers) => {
    const markdown = '#### Review notes\n\nBody text';
    expect(roundTrip(markdown, transformers)).toEqual({
      tag: 'h4',
      markdown,
    });
  });
});
