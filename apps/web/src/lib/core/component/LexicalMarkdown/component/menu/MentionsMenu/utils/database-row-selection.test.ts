import { createEditor } from 'lexical';
import { describe, expect, it, vi } from 'vitest';

const { recordMention } = vi.hoisted(() => ({ recordMention: vi.fn() }));
vi.mock('@core/signal/mention', () => ({ recordMention }));
vi.mock('@core/constant/allBlocks', () => ({ fileTypeToBlockName: vi.fn() }));
vi.mock('../../../../plugins', () => ({
  REMOVE_INLINE_SEARCH_COMMAND: 'remove-search',
}));
vi.mock('../../../../plugins/mentions', () => ({
  INSERT_AGENT_SESSION_MENTION_COMMAND: 'insert-session',
  INSERT_BOOKING_LINK_MENTION_COMMAND: 'insert-booking-link',
  INSERT_DOCUMENT_MENTION_COMMAND: 'insert-document',
  INSERT_DATE_MENTION_COMMAND: 'insert-date',
  INSERT_GROUP_MENTION_COMMAND: 'insert-group',
}));
vi.mock('../../../../utils/mentionsUtils', () => ({
  handleUserMention: vi.fn(),
}));

import { createItemHandler } from './mentionHandlers';

describe('database row mention selection', () => {
  it('inserts a database_row document mention with databaseId and tableId blockParams', async () => {
    const editor = createEditor();
    const dispatchCommand = vi
      .spyOn(editor, 'dispatchCommand')
      .mockReturnValue(true);
    const handler = createItemHandler({
      editor,
      blockId: 'doc-1',
      blockName: 'md',
    });

    await handler({
      kind: 'databaseRow',
      id: 'row-42',
      data: {
        id: 'row-42',
        databaseId: 'db-7',
        tableId: 'tbl-3',
        title: 'Q4 Launch Plan',
        tableName: 'Milestones',
        databaseName: 'Roadmap',
        updatedAt: '2026-12-09T18:00:00Z',
      },
    });

    expect(dispatchCommand).toHaveBeenNthCalledWith(
      1,
      'remove-search',
      undefined
    );
    expect(dispatchCommand).toHaveBeenNthCalledWith(2, 'insert-document', {
      documentId: 'row-42',
      documentName: 'Q4 Launch Plan',
      blockName: 'database_row',
      blockParams: { databaseId: 'db-7', tableId: 'tbl-3' },
    });
  });

  it('falls back to Untitled row when the row title is empty', async () => {
    const editor = createEditor();
    const dispatchCommand = vi
      .spyOn(editor, 'dispatchCommand')
      .mockReturnValue(true);
    const handler = createItemHandler({
      editor,
    });

    await handler({
      kind: 'databaseRow',
      id: 'row-99',
      data: {
        id: 'row-99',
        databaseId: 'db-7',
        tableId: 'tbl-3',
        title: '',
        tableName: 'Milestones',
        databaseName: 'Roadmap',
        updatedAt: '2026-12-09T18:00:00Z',
      },
    });

    expect(dispatchCommand).toHaveBeenNthCalledWith(2, 'insert-document', {
      documentId: 'row-99',
      documentName: 'Untitled row',
      blockName: 'database_row',
      blockParams: { databaseId: 'db-7', tableId: 'tbl-3' },
    });
  });
});
