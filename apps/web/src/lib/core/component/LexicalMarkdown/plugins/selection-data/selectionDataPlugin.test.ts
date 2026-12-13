import { $createListNode, type ListType } from '@lexical/list';
import {
  NodeReplacements,
  SupportedNodeTypes,
} from '@macro-inc/lexical-core/node-list';
import { $isTaskListNode } from '@macro-inc/lexical-core/nodes/TaskListNode';
import { createEditor } from 'lexical';
import { describe, expect, it } from 'vitest';
import { nodeType } from './selectionDataPlugin';

describe('nodeType', () => {
  it.each<[ListType, string]>([
    ['bullet', 'list-bullet'],
    ['number', 'list-number'],
    ['check', 'list-check'],
  ])('names a document %s list %s', (listType, expected) => {
    const editor = createEditor({
      namespace: 'selection-data-test',
      nodes: [...SupportedNodeTypes, ...NodeReplacements],
      onError: (error) => {
        throw error;
      },
    });
    editor.update(
      () => {
        const list = $createListNode(listType);
        expect($isTaskListNode(list)).toBe(true);
        expect(nodeType(list)).toBe(expected);
      },
      { discrete: true }
    );
  });
});
