import { throwOnErr } from '@core/util/result';
import { emailClient } from '@service-email/client';
import type { Message } from '@service-email/generated/schemas';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { usePanePoll } from '../pane-poll';
import { emailKeys } from './keys';

const SCHEDULED_PAGE_SIZE = 100;

async function fetchScheduledInbox(linkId: string): Promise<Message[]> {
  const messages: Message[] = [];
  let offset = 0;

  for (;;) {
    const page = await throwOnErr(() =>
      emailClient.getScheduledMessages(
        { offset, limit: SCHEDULED_PAGE_SIZE },
        linkId
      )
    );
    messages.push(...page.messages);
    if (page.messages.length < SCHEDULED_PAGE_SIZE) return messages;
    offset += page.messages.length;
  }
}

export async function fetchScheduledMessages(
  linkIds: string[]
): Promise<Message[]> {
  const inboxes = await Promise.all(linkIds.map(fetchScheduledInbox));
  return inboxes
    .flat()
    .filter(
      (message) =>
        message.is_draft &&
        !message.is_sent &&
        message.scheduled_send_time != null
    )
    .sort(
      (left, right) =>
        new Date(left.scheduled_send_time!).getTime() -
        new Date(right.scheduled_send_time!).getTime()
    );
}

function scheduledMessagesQueryOptions(
  linkIds: string[],
  enabled: boolean,
  live: boolean
) {
  const selectedLinkIds = [...linkIds].sort();
  return queryOptions({
    queryKey: emailKeys.scheduledMessages(selectedLinkIds).queryKey,
    enabled: enabled && selectedLinkIds.length > 0,
    queryFn: () => fetchScheduledMessages(selectedLinkIds),
    refetchInterval: live ? 15_000 : false,
    refetchOnReconnect: 'always',
    refetchOnWindowFocus: 'always',
  });
}

export function useScheduledMessagesQuery(
  linkIds: Accessor<string[]>,
  enabled: Accessor<boolean>
) {
  // Polls only while the view's pane is on screen (not a background tab).
  const live = usePanePoll(
    () => emailKeys.scheduledMessages([...linkIds()].sort()).queryKey
  );
  return useQuery(() =>
    scheduledMessagesQueryOptions(linkIds(), enabled(), live())
  );
}
