import {
  searchClient as realSearchClient,
  type SearchArgs,
} from '@service-search/client';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { ok } from 'neverthrow';
import { createSignal } from 'solid-js';

export const [globalSearchRequests, setGlobalSearchRequests] = createSignal<
  unknown[]
>([]);
const timestamp = '2026-10-23T12:00:00Z';
const messages = [
  {
    id: 'julia-message',
    sender: 'macro|julia@macro.com',
    content: 'Julia shared the budget for next quarter.',
  },
  {
    id: 'john-message',
    sender: 'macro|john@example.com',
    content: 'John reviewed the budget forecast.',
  },
];
const documents: { name: string; subType?: 'task' | 'snippet' }[] = [
  { name: 'Investor update' },
  { name: 'Hiring plan' },
  { name: 'How Blowholes Work' },
  { name: 'Scope guide' },
  { name: 'Scope task', subType: 'task' },
  { name: 'Scope snippet', subType: 'snippet' },
];

/**
 * A document whose matches fall on both sides of where a page's result budget
 * runs out: two on the first page and two on the next.
 */
function splitDocumentPage(cursor: string | null | undefined) {
  const second = cursor === 'minutes-2';
  const nodes = second ? ['node-3', 'node-4'] : ['node-1', 'node-2'];
  const result: UnifiedSearchResponseItem = {
    type: 'document',
    id: 'board-minutes',
    document_id: 'board-minutes',
    document_name: 'Board minutes',
    name: 'Board minutes',
    owner_id: 'fixture',
    file_type: 'md',
    document_search_results: nodes.map((node) => ({
      node_id: node,
      highlight: { content: [`<macro_em>Minutes</macro_em> of ${node}`] },
    })),
    metadata: { created_at: timestamp, updated_at: timestamp },
  };
  return { results: [result], next_cursor: second ? null : 'minutes-2' };
}

async function answerSearch(args: SearchArgs) {
  setGlobalSearchRequests((previous) => [
    ...previous,
    { kind: 'search', ...args.request },
  ]);
  // As the search service reads typed operators: `from:` with an address
  // names a sender, and the other operators narrow it, so only the words
  // are matched.
  const terms = args.request.query.split(/\s+/).filter(Boolean);
  const typedSenders = terms.flatMap((term) => {
    const sender = /^from:(\S+@\S+)$/i.exec(term)?.[1];
    return sender ? [`macro|${sender.toLowerCase()}`] : [];
  });
  const query = terms
    .filter((term) => !/^-?[a-z_]+:/i.test(term))
    .join(' ')
    .toLowerCase();
  const senders = [
    ...(args.request.filters?.channel_filters?.sender_ids ?? []),
    ...typedSenders,
  ];
  const channelIds = args.request.filters?.channel_filters?.channel_ids;
  const documentsExcluded =
    args.request.filters?.document_filters?.document_ids?.includes(
      '00000000-0000-0000-0000-000000000000'
    );
  const results: UnifiedSearchResponseItem[] = [];
  for (const message of messages) {
    if (senders?.length && !senders.includes(message.sender)) continue;
    if (channelIds?.length && !channelIds.includes('sales-channel')) continue;
    if (!message.content.toLowerCase().includes(query)) continue;
    results.push({
      type: 'channelMessage',
      id: 'sales-channel',
      channel_id: 'sales-channel',
      channel_name: 'sales',
      channel_type: 'public',
      message_id: message.id,
      sender_id: message.sender,
      highlight: { content: [message.content] },
      created_at: timestamp,
      updated_at: timestamp,
    });
  }
  if (!documentsExcluded)
    for (const [index, { name, subType }] of documents.entries()) {
      if (!name.toLowerCase().includes(query)) continue;
      results.push({
        type: 'document',
        id: `search-document-${index}`,
        document_id: `search-document-${index}`,
        document_name: name,
        name,
        owner_id: 'fixture',
        file_type: 'md',
        sub_type: subType,
        document_search_results: [],
        metadata: { created_at: timestamp, updated_at: timestamp },
      });
    }
  return ok({ results, next_cursor: null });
}

export const searchClient = {
  ...realSearchClient,
  async search(args: SearchArgs) {
    return args.request.query.trim() === 'minutes'
      ? ok(splitDocumentPage(args.params.cursor))
      : answerSearch(args);
  },
};
