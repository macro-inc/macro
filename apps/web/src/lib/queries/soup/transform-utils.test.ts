import { canMarkNotDone } from '@app/features/next-soup/actions/can-mark-not-done';
import { isTaskEntity } from '@entity/types/entity';
import { getTaskStatus } from '@entity/utils/task-properties';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { describe, expect, it, vi } from 'vitest';
import { createSearchResponseItemMapper } from './transform-utils';

vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: {},
  fileTypeToBlockName: vi.fn(),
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

describe('task search results', () => {
  it("keep a Status's selected option, with its color", () => {
    const result = {
      type: 'document',
      id: 'task',
      document_id: 'task',
      document_name: 'Ship it',
      name: 'Ship it',
      owner_id: 'owner',
      document_search_results: [],
      file_type: 'md',
      sub_type: 'task',
      metadata: {
        created_at: '2026-09-01T00:00:00Z',
        updated_at: '2026-09-01T00:00:00Z',
      },
      properties: [
        {
          id: 'assignment',
          definition: {
            id: SYSTEM_PROPERTY_IDS.STATUS,
            display_name: 'Status',
            data_type: 'SELECT_STRING',
            is_metadata: false,
            is_multi_select: false,
            is_system: true,
            owner: { scope: 'system' },
            specific_entity_type: null,
            created_at: '2026-09-01T00:00:00Z',
            updated_at: '2026-09-01T00:00:00Z',
          },
          value: { type: 'SelectOption', value: ['team-doing'] },
          selected_options: [
            {
              id: 'team-doing',
              group: 'started',
              source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
              display_order: 1,
              color: '#E5484D',
            },
          ],
        },
      ],
    } satisfies UnifiedSearchResponseItem;

    const [entity] = createSearchResponseItemMapper([])(result, 'ship');

    expect(entity && isTaskEntity(entity) && getTaskStatus(entity)).toEqual({
      id: 'team-doing',
      group: 'started',
      source_option_id: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
      display_order: 1,
      color: '#E5484D',
    });
  });
});
