import {
  $createHeadingNode,
  $isHeadingNode,
  HeadingNode,
} from '@lexical/rich-text';
import {
  $createCalloutNode,
  $isCalloutNode,
  CalloutNode,
  COLLABORATION_TAG,
} from '@macro-inc/lexical-core';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
  HISTORIC_TAG,
  type LexicalEditor,
} from 'lexical';
import { createRoot } from 'solid-js';
import { createStore } from 'solid-js/store';
import { describe, expect, it } from 'vitest';
import type { AccessoryStore } from '../node-accessory/nodeAccessoryPlugin';
import { calloutPlugin } from './calloutPlugin';

function createEditorWithCallouts(): LexicalEditor {
  // Not headless: the plugin's tone menus listen for mutations.
  const editor = createEditor({
    nodes: [CalloutNode, HeadingNode],
    onError: (error) => {
      throw error;
    },
  });
  createRoot(() => {
    const [accessories, setAccessories] = createStore<AccessoryStore>({});
    calloutPlugin({ accessories, setAccessories, isEditable: () => true })(
      editor
    );
  });
  return editor;
}

/** Records the tags of every update that changed the document. */
function recordWrites(editor: LexicalEditor): Set<string>[] {
  const writes: Set<string>[] = [];
  editor.registerUpdateListener(({ tags, dirtyElements }) => {
    if (dirtyElements.size > 0) writes.push(new Set(tags));
  });
  return writes;
}

/** Commits any update queued behind the last one. */
function flushUpdates(editor: LexicalEditor): Promise<void> {
  return new Promise((resolve) =>
    editor.update(() => {}, { onUpdate: resolve })
  );
}

/**
 * A remote update is never written back to the shared document, so a repair
 * made inside it would stay local. Each repair must be its own update, not
 * tagged as remote.
 */
function expectRepairedSeparately(writes: Set<string>[]) {
  expect(writes).toHaveLength(2);
  expect(writes[0].has(COLLABORATION_TAG)).toBe(true);
  expect(writes[1].has(COLLABORATION_TAG)).toBe(false);
  expect(writes[1].has(HISTORIC_TAG)).toBe(true);
}

describe('callout plugin', () => {
  it('moves a block a remote edit put in a callout out in a shared update', async () => {
    const editor = createEditorWithCallouts();
    editor.update(
      () => {
        $getRoot().append(
          $createCalloutNode().append(
            $createParagraphNode().append($createTextNode('body'))
          )
        );
      },
      { discrete: true }
    );
    const writes = recordWrites(editor);

    editor.update(
      () => {
        const callout = $getRoot().getFirstChildOrThrow();
        if (!$isCalloutNode(callout)) return;
        callout.append($createHeadingNode('h2').append($createTextNode('h')));
      },
      { discrete: true, tag: COLLABORATION_TAG }
    );
    await flushUpdates(editor);

    editor.read(() => {
      const [callout, heading] = $getRoot().getChildren();
      expect($isCalloutNode(callout)).toBe(true);
      expect($isHeadingNode(heading)).toBe(true);
    });
    expectRepairedSeparately(writes);
  });

  it('removes an empty callout a remote edit added, in a shared update', async () => {
    const editor = createEditorWithCallouts();
    editor.update(
      () => {
        $getRoot().append(
          $createParagraphNode().append($createTextNode('after'))
        );
      },
      { discrete: true }
    );
    const writes = recordWrites(editor);

    editor.update(
      () => {
        $getRoot().getFirstChildOrThrow().insertBefore($createCalloutNode());
      },
      { discrete: true, tag: COLLABORATION_TAG }
    );
    await flushUpdates(editor);

    editor.read(() => {
      expect($getRoot().getChildren().some($isCalloutNode)).toBe(false);
      expect($getRoot().getTextContent()).toBe('after');
    });
    expectRepairedSeparately(writes);
  });

  it('normalizes a local edit in the same update', () => {
    const editor = createEditorWithCallouts();
    const writes = recordWrites(editor);
    editor.update(
      () => {
        $getRoot().append($createCalloutNode());
      },
      { discrete: true }
    );
    editor.read(() => {
      const callout = $getRoot().getFirstChild();
      expect($isCalloutNode(callout) && callout.getChildrenSize()).toBe(1);
    });
    expect(writes).toHaveLength(1);
  });
});
