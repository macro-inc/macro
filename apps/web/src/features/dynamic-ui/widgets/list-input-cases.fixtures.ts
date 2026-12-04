import type { Query } from '@app/features/next-soup/filters/filter-store';
import type { GroupBy } from '../generated/types';

const id = (n: number) =>
  `00000000-0000-4000-800f-${n.toString(16).padStart(12, '0')}`;

const QUERIES: Record<string, Query> = {
  all: {},
  documents: { include: { documentId: [id(1), id(2)] } },
  refs: {
    include: {
      documentId: [id(1)],
      chatId: [id(2)],
      channelId: [id(3)],
      folderId: [id(4)],
      threadId: [id(5)],
      callId: [id(6)],
      crmCompanyId: [id(7)],
    },
  },
  tasks: { include: { subType: ['task'] } },
  inbox: { emailView: 'inbox', include: { threadId: [id(5)] } },
};

/** List widget sources over every grouping, by case name. */
export function listInputCases(): Record<
  string,
  { query: Query; groupBy?: GroupBy }
> {
  const cases: Record<string, { query: Query; groupBy?: GroupBy }> = {};
  for (const [name, query] of Object.entries(QUERIES))
    for (const groupBy of [
      undefined,
      'date',
      'entity_type',
      'project',
    ] as const)
      cases[`list.${name}.${groupBy ?? 'flat'}`] = { query, groupBy };
  return cases;
}
