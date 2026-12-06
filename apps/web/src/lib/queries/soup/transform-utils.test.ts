import { canMarkNotDone } from '@app/features/next-soup/actions/can-mark-not-done';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { describe, expect, it, vi } from 'vitest';
import { createSearchResponseItemMapper } from './transform-utils';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: {},
  itemToSafeName: vi.fn(),
}));
vi.mock('@core/context/channels', () => ({ useChannelDirectory: vi.fn() }));
vi.mock('@core/user', () => ({ emailToId: vi.fn() }));

describe('email search results', () => {
  it.each([true, false])(
    'carries whether a thread out of the inbox ever received mail (%s)',
    (hasReceivedMail) => {
      const result = {
        type: 'email',
        id: 'thread',
        thread_id: 'thread',
        link_id: 'inbox',
        owner_id: 'owner',
        user_id: 'owner',
        name: 'Quarterly invoice',
        participants: [],
        email_message_search_results: [],
        created_at: '2026-09-01T00:00:00Z',
        updated_at: '2026-09-01T00:00:00Z',
        inbox_visible: false,
        has_received_mail: hasReceivedMail,
        is_draft: false,
        is_important: false,
        is_read: true,
      } satisfies UnifiedSearchResponseItem;

      const [entity] = createSearchResponseItemMapper([])(result, 'invoice');

      expect(entity).toMatchObject({
        type: 'email',
        done: true,
        hasReceivedMail,
      });
      expect(entity && canMarkNotDone(entity)).toBe(hasReceivedMail);
    }
  );

  it('treats a result without the field (an older server or a saved tool result) as received', () => {
    const result = {
      type: 'email',
      id: 'thread',
      thread_id: 'thread',
      link_id: 'inbox',
      owner_id: 'owner',
      user_id: 'owner',
      name: 'Quarterly invoice',
      participants: [],
      email_message_search_results: [],
      created_at: '2026-09-01T00:00:00Z',
      updated_at: '2026-09-01T00:00:00Z',
      inbox_visible: false,
      is_draft: false,
      is_important: false,
      is_read: true,
    } satisfies UnifiedSearchResponseItem;

    const [entity] = createSearchResponseItemMapper([])(result, 'invoice');

    expect(entity && canMarkNotDone(entity)).toBe(true);
  });

  it.each([
    ['type:email -from:pat@example.com OR -from:me dev-verify', ['dev-verify']],
    ['-from:pat@example.com or -from:me dev-verify', ['dev-verify']],
    ['type:email from:ana OR from:me workers', ['workers']],
    ['label:travel OR label:receipts workers', ['workers']],
    ['workers -invoice "and pages"', ['workers', 'and pages']],
  ])(
    'marks a sender with the words %s looks for, not its operators',
    (query, words) => {
      const result = {
        type: 'email',
        id: 'thread',
        thread_id: 'thread',
        link_id: 'inbox',
        owner_id: 'owner',
        user_id: 'owner',
        name: 'Deploy finished',
        participants: [],
        email_message_search_results: [
          {
            bcc: [],
            cc: [],
            labels: [],
            recipients: [],
            pretty_sender: 'Workers and Pages',
            sender: 'workers@example.com',
            highlight: { sender: '<macro_em>workers@example.com</macro_em>' },
          },
        ],
        created_at: '2026-09-01T00:00:00Z',
        updated_at: '2026-09-01T00:00:00Z',
        inbox_visible: true,
        is_draft: false,
        is_important: false,
        is_read: true,
      } satisfies UnifiedSearchResponseItem;

      const [entity] = createSearchResponseItemMapper([])(result, query);

      expect(entity?.search.senderHighlightTerms).toEqual([
        'workers@example.com',
        ...words,
      ]);
    }
  );
});
