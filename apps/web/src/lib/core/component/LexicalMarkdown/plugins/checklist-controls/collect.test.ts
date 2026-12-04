import {
  $createListItemNode,
  $createListNode,
  ListItemNode,
  ListNode,
} from '@lexical/list';
import {
  $createDocumentMentionNode,
  $setTaskListViewSettings,
  DocumentMentionNode,
} from '@macro-inc/lexical-core';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import {
  $createParagraphNode,
  $createTextNode,
  $getRoot,
  createEditor,
} from 'lexical';
import { describe, expect, it } from 'vitest';
import { $collectChecklistMeta } from './collect';
import {
  effectiveItem,
  normalizeSettings,
  planChecklist,
  STATUS_OPTION_ID,
  STATUS_ORDER,
} from './model';

function makeEditor() {
  return createEditor({
    nodes: [ListNode, ListItemNode, DocumentMentionNode],
    onError: (error) => {
      throw error;
    },
  });
}

describe('task-list controls', () => {
  it('collects every checklist, but only task mentions make items tasks', () => {
    const editor = makeEditor();
    editor.update(
      () => {
        const list = $createListNode('check').append(
          $createListItemNode(true).append(
            $createTextNode('Plain checkbox !!!')
          ),
          $createListItemNode(false).append(
            $createDocumentMentionNode({
              documentId: 'document-id',
              documentName: 'Document',
              blockName: 'md',
            })
          )
        );
        $setTaskListViewSettings(list, { filters: { status: ['done'] } });
        $getRoot().append(
          list,
          $createParagraphNode(),
          $createListNode('check').append(
            $createListItemNode(false).append($createTextNode('Another list'))
          )
        );
      },
      { discrete: true }
    );

    const lists = Object.values(editor.read($collectChecklistMeta));
    expect(lists).toHaveLength(2);
    // A plain document mention is not a task, so no item qualifies the list
    // for the filter control.
    expect(
      lists.every((meta) => meta.items.every((item) => item.taskId === null))
    ).toBe(true);
    expect(lists[0].settings).toEqual({ filters: { status: ['done'] } });
  });

  it('marks only items that mention a task', () => {
    const editor = makeEditor();
    editor.update(
      () => {
        $getRoot().append(
          $createListNode('check').append(
            $createListItemNode(false).append($createTextNode('Ordinary list'))
          ),
          $createParagraphNode(),
          $createListNode('check').append(
            $createListItemNode(false).append($createTextNode('Plain item')),
            $createListItemNode(false).append(
              $createDocumentMentionNode({
                documentId: 'task-id',
                documentName: 'Task',
                blockName: 'task',
              })
            )
          )
        );
      },
      { discrete: true }
    );

    const lists = Object.values(editor.read($collectChecklistMeta));
    expect(lists).toHaveLength(2);
    const taskIds = lists.map((meta) => meta.items.map((item) => item.taskId));
    expect(taskIds).toContainEqual([null]);
    expect(taskIds).toContainEqual([null, 'task-id']);
  });

  it('drops the task marker when the mention is replaced with plain text', () => {
    const editor = makeEditor();
    editor.update(
      () => {
        $getRoot().append(
          $createListNode('check').append(
            $createListItemNode(false).append(
              $createDocumentMentionNode({
                documentId: 'task-id',
                documentName: 'Task',
                blockName: 'task',
              })
            )
          )
        );
      },
      { discrete: true }
    );
    const before = Object.values(editor.read($collectChecklistMeta));
    expect(before[0].items.map((item) => item.taskId)).toEqual(['task-id']);

    editor.update(
      () => {
        const list = $getRoot().getFirstChildOrThrow<ListNode>();
        list
          .getFirstChildOrThrow<ListItemNode>()
          .clear()
          .append($createTextNode('Plain item'));
      },
      { discrete: true }
    );

    const after = Object.values(editor.read($collectChecklistMeta));
    expect(after).toHaveLength(1);
    expect(after[0].items.map((item) => item.taskId)).toEqual([null]);
  });

  it('counts linked tasks by successful completion rather than a stale checkbox', () => {
    const base = {
      leadingKeys: [],
      attachedKeys: [],
      mentionAssignees: [],
      mentionDue: null,
      markerPriority: null,
      taskId: 'task-id',
    };
    const notStartedTask = {
      statusOptionId: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
      priorityOptionId: null,
      assigneeIds: [],
      due: null,
    };
    const items = [
      effectiveItem(
        { ...base, key: 'ticked', checked: true, text: 'Ticked' },
        notStartedTask,
        (id) => id
      ),
      effectiveItem(
        { ...base, key: 'open', checked: false, text: 'Open' },
        notStartedTask,
        (id) => id
      ),
      effectiveItem(
        {
          ...base,
          key: 'closed',
          checked: false,
          text: 'Closed in tasks view',
        },
        {
          ...notStartedTask,
          statusOptionId: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
        },
        (id) => id
      ),
    ];

    const plan = planChecklist(items, normalizeSettings(null), new Date());
    expect(plan.progress).toEqual({
      done: 1,
      total: 3,
      canceled: 0,
      denominator: 3,
    });
  });

  it('keeps canceled and unknown linked tasks out of successful completion', () => {
    const base = {
      key: 'task',
      leadingKeys: [],
      attachedKeys: [],
      checked: true,
      text: 'Task',
      mentionAssignees: [],
      mentionDue: null,
      markerPriority: null,
      taskId: 'task-id',
    };
    const task = { priorityOptionId: null, assigneeIds: [], due: null };
    const items = [
      effectiveItem(
        base,
        { ...task, statusOptionId: PROPERTY_OPTION_IDS.STATUS.CANCELED },
        (id) => id
      ),
      effectiveItem(
        { ...base, key: 'unknown' },
        { ...task, statusOptionId: 'unknown-status' },
        (id) => id
      ),
      effectiveItem(
        { ...base, key: 'plain', taskId: null },
        undefined,
        (id) => id
      ),
    ];

    expect(items[1].status).toBe('unknown');
    expect(
      planChecklist(items, normalizeSettings(null), new Date()).progress
    ).toEqual({
      done: 1,
      total: 3,
      canceled: 1,
      denominator: 2,
    });
  });

  it('can isolate a linked Backlog task through the offered status choices', () => {
    const base = {
      leadingKeys: [],
      attachedKeys: [],
      checked: false,
      text: 'Task',
      mentionAssignees: [],
      mentionDue: null,
      markerPriority: null,
      taskId: 'task-id',
    };
    const task = { priorityOptionId: null, assigneeIds: [], due: null };
    const items = [
      effectiveItem(
        { ...base, key: 'backlog' },
        { ...task, statusOptionId: PROPERTY_OPTION_IDS.STATUS.BACKLOG },
        (id) => id
      ),
      effectiveItem(
        { ...base, key: 'unstarted' },
        { ...task, statusOptionId: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED },
        (id) => id
      ),
    ];
    const selected = STATUS_ORDER.find(
      (status) =>
        STATUS_OPTION_ID[status] === PROPERTY_OPTION_IDS.STATUS.BACKLOG
    );
    const settings = normalizeSettings({
      filters: { status: selected ? [selected] : [] },
    });
    expect(planChecklist(items, settings, new Date()).rows).toEqual([
      { key: 'backlog', dimmed: false },
      { key: 'unstarted', dimmed: true },
    ]);
  });

  it('dims filtered items even when an older saved setting requests hiding them', () => {
    // `hideFiltered` was written by an older build; hiding was removed.
    const legacySettings = {
      filters: { status: ['done'] },
      hideFiltered: true,
    };
    const settings = normalizeSettings(legacySettings);
    const item = effectiveItem(
      {
        key: 'item',
        leadingKeys: [],
        attachedKeys: [],
        checked: false,
        text: 'Task',
        mentionAssignees: [],
        mentionDue: null,
        markerPriority: null,
        taskId: 'task-id',
      },
      undefined,
      (id) => id
    );

    expect(planChecklist([item], settings, new Date()).rows).toEqual([
      { key: 'item', dimmed: true },
    ]);
  });
});
