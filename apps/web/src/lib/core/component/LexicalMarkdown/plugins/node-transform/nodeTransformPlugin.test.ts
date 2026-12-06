import { createHeadlessEditor } from '@lexical/headless';
import { $createHeadingNode, HeadingNode, QuoteNode } from '@lexical/rich-text';
import {
  $createCalloutNode,
  $isCalloutNode,
  CalloutNode,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createRangeSelection,
  $createTextNode,
  $getRoot,
  $getSelection,
  $isRangeSelection,
  $setSelection,
  type TextNode,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { NODE_TRANSFORM, nodeTransformPlugin } from './nodeTransformPlugin';

describe('block formatting selection boundaries', () => {
  for (const backward of [false, true]) {
    for (const endAtBlockStart of [false, true]) {
      it.each(['quote', 'heading1'] as const)(
        `applies %s with backward=${backward}, endAtBlockStart=${endAtBlockStart}`,
        (format) => {
          const editor = createHeadlessEditor({
            nodes: [HeadingNode, QuoteNode],
            onError: (error) => {
              throw error;
            },
          });
          const unregister = nodeTransformPlugin()(editor);
          editor.update(
            () => {
              const first = $createTextNode('First paragraph');
              const middle = $createTextNode('Second paragraph');
              const last = $createTextNode('Third paragraph');
              $getRoot().append(
                $createParagraphNode().append(first),
                $createParagraphNode().append(middle),
                $createParagraphNode().append(last)
              );
              const selection = $createRangeSelection();
              const start = backward ? selection.focus : selection.anchor;
              const end = backward ? selection.anchor : selection.focus;
              start.set(first.getKey(), 0, 'text');
              end.set(
                last.getKey(),
                endAtBlockStart ? 0 : last.getTextContentSize(),
                'text'
              );
              $setSelection(selection);
              const selectedText = selection.getTextContent();

              editor.dispatchCommand(NODE_TRANSFORM, format);

              const type = format === 'quote' ? 'quote' : 'heading';
              expect(
                $getRoot()
                  .getChildren()
                  .map((node) => node.getType())
              ).toEqual([type, type, endAtBlockStart ? 'paragraph' : type]);
              const updatedSelection = $getSelection();
              expect($isRangeSelection(updatedSelection)).toBe(true);
              if ($isRangeSelection(updatedSelection)) {
                expect(updatedSelection.isBackward()).toBe(backward);
                expect(updatedSelection.getTextContent()).toBe(selectedText);
              }
            },
            { discrete: true }
          );
          unregister();
        }
      );
    }
  }
});

describe('callout block formatting', () => {
  function setup() {
    const editor = createHeadlessEditor({
      nodes: [HeadingNode, QuoteNode, CalloutNode],
      onError: (error) => {
        throw error;
      },
    });
    return { editor, unregister: nodeTransformPlugin()(editor) };
  }

  function selectAcross(from: TextNode, to: TextNode, toOffset: number) {
    const selection = $createRangeSelection();
    selection.anchor.set(from.getKey(), 0, 'text');
    selection.focus.set(to.getKey(), toOffset, 'text');
    $setSelection(selection);
  }

  it('wraps the selected blocks, leaving one the range only touches', () => {
    const { editor, unregister } = setup();
    editor.update(
      () => {
        const [a, b, c] = ['a', 'b', 'c'].map((text) => $createTextNode(text));
        $getRoot().append(
          $createHeadingNode('h2').append(a),
          $createParagraphNode().append(b),
          $createParagraphNode().append(c)
        );
        selectAcross(a, c, 0);
        expect(editor.dispatchCommand(NODE_TRANSFORM, 'callout')).toBe(true);
        const [callout, after] = $getRoot().getChildren();
        expect($isCalloutNode(callout)).toBe(true);
        expect(callout.getTextContent()).toBe('a\n\nb');
        expect(after.getTextContent()).toBe('c');
        expect($isCalloutNode(after)).toBe(false);
      },
      { discrete: true }
    );
    unregister();
  });

  it('turns blocks inside a callout into normal text outside it', () => {
    const { editor, unregister } = setup();
    editor.update(
      () => {
        const [a, b, c] = ['a', 'b', 'c'].map((text) => $createTextNode(text));
        $getRoot().append(
          $createCalloutNode('warning').append(
            $createParagraphNode().append(a),
            $createParagraphNode().append(b),
            $createParagraphNode().append(c)
          )
        );
        selectAcross(b, b, 1);
        editor.dispatchCommand(NODE_TRANSFORM, 'paragraph');
        const children = $getRoot().getChildren();
        expect(children.map((node) => node.getType())).toEqual([
          'callout',
          'paragraph',
          'callout',
        ]);
        expect(children.map((node) => node.getTextContent())).toEqual([
          'a',
          'b',
          'c',
        ]);
      },
      { discrete: true }
    );
    unregister();
  });

  it('is unavailable where callouts are not registered', () => {
    const editor = createHeadlessEditor({
      nodes: [HeadingNode, QuoteNode],
      onError: (error) => {
        throw error;
      },
    });
    const unregister = nodeTransformPlugin()(editor);
    editor.update(
      () => {
        const text = $createTextNode('a');
        $getRoot().append($createParagraphNode().append(text));
        selectAcross(text, text, 1);
        expect(editor.dispatchCommand(NODE_TRANSFORM, 'callout')).toBe(false);
        expect($getRoot().getFirstChild()?.getType()).toBe('paragraph');
      },
      { discrete: true }
    );
    unregister();
  });
});
