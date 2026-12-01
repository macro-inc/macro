import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  type InboxCardDisplayItem,
  TaskCardLayout,
  threadCardText,
} from './inbox-card-layouts';

vi.mock(
  '@app/features/next-soup/soup-view/views/tasks/list-property-value',
  () => ({
    ListPropertyValue: (props: { property: Property }) => (
      <button>
        {props.property.displayName}: {String(props.property.value)}
      </button>
    ),
  })
);
vi.mock('@core/component/EntityIcon', () => ({
  EntityIcon: () => null,
  getEntityIconType: () => 'task',
}));
vi.mock(
  '@core/component/LexicalMarkdown/component/core/StaticMarkdown',
  () => ({ StaticMarkdown: () => null })
);
vi.mock('@property/context/PropertiesContext', () => ({
  PropertiesProvider: (props: { children: JSX.Element }) => props.children,
}));
vi.mock('@queries/properties/entity', () => ({
  useBulkSaveEntityPropertiesMutation: () => ({ mutateAsync: vi.fn() }),
}));

afterEach(cleanup);

const priority = (value: string) =>
  ({
    id: 'priority-assignment',
    definition: {
      id: SYSTEM_PROPERTY_IDS.PRIORITY,
      display_name: 'Priority',
      data_type: 'SELECT_STRING',
      is_multi_select: false,
      is_metadata: false,
      is_system: true,
      owner: { scope: 'system' },
      created_at: new Date(0).toISOString(),
      updated_at: new Date(0).toISOString(),
    },
    value: { type: 'SelectOption', value: [value] },
  }) as unknown as SoupProperty;

const taskItem = (value: string) =>
  ({
    entity: {
      id: 'task',
      name: 'Task',
      type: 'document',
      fileType: 'md',
      subType: { type: 'task' },
      ownerId: 'macro|owner@example.com',
      properties: [priority(value)],
    },
    unread: false,
  }) as unknown as InboxCardDisplayItem;

it('keeps a focused pill through each fresh emission of the task', () => {
  const [item, setItem] = createSignal(taskItem('low'));
  render(() => <TaskCardLayout item={item()} />);
  const pill = screen.getByRole('button', { name: /^Priority/ });
  pill.focus();

  setItem(taskItem('low'));
  setItem(taskItem('high'));

  expect(document.activeElement).toBe(pill);
});

/** A quote of another message, as a reply opens with it. */
const QUOTE =
  '<m-reply-target>{"parent":{"type":"channel","id":"channel"},"targetMessageId":"root","targetThreadId":"root","displayText":"Ship Friday?","senderId":"Ana"}</m-reply-target>\n\n';

/** A notification of a reply in a thread whose root says "Ship Friday?". */
const replyItem = (
  messageContent: string,
  options: { hasAttachments?: boolean; previewAttachments?: number } = {}
) =>
  ({
    entity: {
      id: 'root',
      type: 'channel_thread',
      name: 'launch',
      channelType: 'public',
      content: 'Ship Friday?',
      attachments: [],
      thread: {
        preview:
          options.previewAttachments === undefined
            ? []
            : [
                {
                  id: 'reply',
                  attachments: Array.from(
                    { length: options.previewAttachments },
                    (_, index) => ({ id: `file-${index}` })
                  ),
                },
              ],
      },
    },
    notification: {
      notification_metadata: {
        tag: 'channel_message_reply',
        content: {
          messageId: 'reply',
          threadId: 'root',
          messageContent,
          hasAttachments: options.hasAttachments,
        },
      },
    },
    unread: true,
  }) as unknown as InboxCardDisplayItem;

it("shows a reply's own words without the quotes it opens with", () => {
  const text = threadCardText(replyItem(`${QUOTE}${QUOTE}On it`));
  expect(text.content).toBe('On it');
  expect(text.context).toBe('Ship Friday?');
});

it('says what a reply of only attachments sent', () => {
  expect(
    threadCardText(replyItem(QUOTE, { previewAttachments: 2 })).content
  ).toBe('sent 2 attachments');
  expect(
    threadCardText(replyItem(QUOTE, { hasAttachments: true })).content
  ).toBe('sent an attachment');
  // Stored before notifications said: an empty message has an attachment.
  expect(threadCardText(replyItem('')).content).toBe('sent an attachment');
});

it('claims no attachment for a reply of only quotes', () => {
  for (const item of [
    replyItem(QUOTE),
    replyItem(QUOTE, { previewAttachments: 0 }),
  ]) {
    const text = threadCardText(item);
    expect(text.content).toBe('');
    expect(text.contentIsAttachmentSummary).toBe(false);
  }
});
