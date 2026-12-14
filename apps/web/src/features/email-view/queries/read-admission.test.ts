import type { EmailEntity } from '@entity';
import type { SoupItemsInput } from '@queries/soup/items';
import { createMemo, createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { emailAdmissionBatches, mergeEmailAdmission } from './read-admission';
import { createReadReceiptEmailSource } from './read-receipt-email-source';

const email = (id: string, isRead = false): EmailEntity => ({
  type: 'email',
  id,
  name: id,
  ownerId: 'viewer',
  isRead,
  isDraft: false,
  isImportant: true,
  done: false,
});
const ids = (emails: EmailEntity[]) => emails.map((email) => email.id);

describe('email read admission order', () => {
  it('keeps missing consecutive read rows between their discovery neighbors', () => {
    const previous = ['a', 'b', 'c', 'd'].map((id) => email(id));
    expect(
      ids(mergeEmailAdmission(previous, [email('a'), email('d')]))
    ).toEqual(['a', 'b', 'c', 'd']);
    expect(ids(previous)).toEqual(['a', 'b', 'c', 'd']);
  });
  it('accepts newer discoveries and later pages without duplicating retained rows', () => {
    const previous = ['a', 'b', 'c'].map((id) => email(id));
    const result = mergeEmailAdmission(previous, [
      email('new'),
      email('a', true),
      email('c'),
      email('older'),
      email('older'),
    ]);
    expect(ids(result)).toEqual(['new', 'a', 'b', 'c', 'older']);
    expect(result[1].isRead).toBe(true);
  });
  it('keeps boundary rows when only one neighbor survives', () => {
    expect(
      ids(
        mergeEmailAdmission(
          ['a', 'b', 'c'].map((id) => email(id)),
          [email('b')]
        )
      )
    ).toEqual(['a', 'b', 'c']);
  });
  it('bounds every admission lookup to its complete ID page', () => {
    const rows = Array.from({ length: 205 }, (_, i) => email(String(i)));
    const batches = emailAdmissionBatches(rows);
    expect(batches.map((batch) => batch.length)).toEqual([100, 100, 5]);
    expect(batches.flat()).toEqual(ids(rows));
  });
});

describe('read receipt list hydration', () => {
  it.each([100, 200])(
    'bounds the first page with %i cached threads',
    (size) => {
      createRoot((dispose) => {
        const records = Array.from({ length: size }, (_, i) =>
          createSignal(email(String(i)))
        );
        const inputs = new Map<SoupItemsInput, string[]>();
        const batches: number[] = [];
        let reads = 0;
        let returned = 0;
        const events = Array.from({ length: 50 }, (_, i) => ({
          thread_id: String(i),
          link_id: 'inbox',
          event: {
            id: String(i),
            message_id: `message-${i}`,
            observed_at: '2026-01-01T00:00:00Z',
            device: 'unknown' as const,
            source: 'image' as const,
            user_id: null,
            reader_name: null,
          },
        }));
        const source = createReadReceiptEmailSource(
          {
            tab: 'read-receipts',
            search: '',
            searchScope: 'all',
            facets: {},
            focusSort: 'importance',
            inboxIds: ['inbox'],
          },
          { tagSets: () => [], tagSetsReady: () => true },
          {
            userId: () => 'viewer',
            facetsReady: () => true,
            links: {
              data: { links: [{ id: 'inbox' }] },
              isPending: false,
              isLoading: false,
              error: null,
              refetch: async () => {},
            },
            collection: () => ({
              data: { pages: [{ events, next_cursor: null }] },
              isPending: false,
              isLoading: false,
              error: null,
              isFetching: false,
              isFetchingNextPage: false,
              hasNextPage: false,
              fetchNextPage: async () => ({}),
              refetch: async () => {},
            }),
            buildInput: (ids) => {
              const input: SoupItemsInput = { limit: 50 };
              inputs.set(input, ids);
              return input;
            },
            hydrate: (input, enabled) => {
              const data = createMemo(() => {
                if (!enabled()) return undefined;
                const ids = inputs.get(input())!;
                reads++;
                batches.push(ids.length);
                const entities = ids.map((id) => records[Number(id)][0]());
                returned = entities.length;
                return { entities, groups: undefined };
              });
              return {
                get data() {
                  return data();
                },
                isPending: false,
                isPlaceholderData: false,
                isFetching: false,
                error: null,
                refresh: async () => {},
              };
            },
            decorate: (entity) => entity,
            matches: () => true,
          }
        );
        expect(source.items()).toHaveLength(50);
        expect({ reads, returned, batches }).toEqual({
          reads: 1,
          returned: 50,
          batches: [50],
        });
        records[size - 1][1](email(String(size - 1), true));
        expect(source.items()).toHaveLength(50);
        expect(reads).toBe(1);
        records[0][1](email('0', true));
        const first = source
          .items()
          .find((row) => row.kind === 'entity' && row.entity.id === '0')!;
        expect(
          first.kind === 'entity' &&
            first.entity.type === 'email' &&
            first.entity.isRead
        ).toBe(true);
        expect({ reads, returned, batches }).toEqual({
          reads: 2,
          returned: 50,
          batches: [50, 50],
        });
        dispose();
      });
    }
  );
});
