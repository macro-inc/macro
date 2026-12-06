import type { MessageListItem } from '@service-storage/messages';
import { describe, expect, it } from 'vitest';
import {
  anchoredBlockIds,
  openBlockThreads,
  threadsOnRemovedBlocks,
} from './blockComments';
import type { Mark } from './commentType';

type Discussion = Pick<MessageListItem, 'id' | 'state'>;

const discussion = (
  id: string,
  anchor: MessageListItem['state']['anchor'],
  state: Partial<MessageListItem['state']> = {}
): Discussion => ({
  id,
  state: {
    root_id: id,
    user_id: 'macro|reader@example.com',
    resolved: false,
    created_at: '2026-12-06T00:00:00Z',
    updated_at: '2026-12-06T00:00:00Z',
    anchor,
    ...state,
  },
});

const onBlock = (blockId: string) =>
  ({ type: 'markdown_block', block_id: blockId }) as const;

describe('whole-block discussions', () => {
  it('lists each anchored block once and skips text marks and deleted threads', () => {
    expect(
      anchoredBlockIds([
        discussion('a', onBlock('image01')),
        discussion('b', { type: 'markdown', mark_id: 'mark' }),
        discussion('c', onBlock('image01')),
        discussion('d', onBlock('para002'), {
          deleted_at: '2026-12-06T00:00:00Z',
        }),
        discussion('e', onBlock('table03')),
      ])
    ).toEqual(['image01', 'table03']);
  });

  it('resolves only open discussions on the removed blocks', () => {
    const threads = [
      discussion('open', onBlock('image01')),
      discussion('resolved', onBlock('image01'), { resolved: true }),
      discussion('other', onBlock('para002')),
      discussion('text', { type: 'markdown', mark_id: 'image01' }),
    ];
    expect(
      threadsOnRemovedBlocks(threads, ['image01']).map((thread) => thread.id)
    ).toEqual(['open']);
    expect(threadsOnRemovedBlocks(threads, [])).toEqual([]);
  });

  it('counts posted, open discussions on one block', () => {
    const mark = (
      id: string,
      blockId: string | undefined,
      fields: Partial<Mark> = {},
      isResolved = false
    ): Mark => ({
      id,
      markNodes: {},
      owner: 'macro|reader@example.com',
      existsOnServer: true,
      isDraft: false,
      block: blockId ? { blockId, rootId: id } : undefined,
      thread: {
        threadId: id,
        rootId: id,
        anchorId: id,
        comments: [],
        isResolved,
      },
      ...fields,
    });
    const marks = {
      open: mark('open', 'image01'),
      resolved: mark('resolved', 'image01', {}, true),
      draft: mark('draft', 'image01', {
        existsOnServer: false,
        isDraft: true,
        thread: undefined,
      }),
      other: mark('other', 'para002'),
      text: mark('text', undefined),
    };
    expect(
      openBlockThreads(marks, 'image01').map((thread) => thread.threadId)
    ).toEqual(['open']);
    expect(openBlockThreads(marks, 'missing')).toEqual([]);
  });
});
