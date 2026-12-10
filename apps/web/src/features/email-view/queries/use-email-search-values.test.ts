import type {
  ContactDirectoryPage,
  readContactDirectory,
} from '@queries/contacts/directory';
import { createContactRecipientSource } from '@queries/contacts/recipient-window';
import {
  createEmailSearchCorrespondents,
  type FetchEmailCorrespondents,
  hasMinCorrespondentQueryLength,
} from '@queries/email/correspondents';
import { ApiLabelType } from '@service-email/generated/schemas/apiLabelType';
import type { EmailCorrespondentSuggestion } from '@service-search/client';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createComponent, createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  createEmailSearchPeople,
  toEmailSearchLabels,
  toEmailSearchPeople,
} from './use-email-search-values';

const user = (id: string, email: string, name?: string | null) => ({
  id,
  data: { email, name },
});

describe('toEmailSearchPeople', () => {
  it('keeps the order, lists each address once and only those mail can reach', () => {
    expect(
      toEmailSearchPeople([
        user('u1', 'Ana@Example.com', 'Ana Lopez'),
        user('u2', 'ana@example.com', 'Ana again'),
        user('u3', 'ada-246c21@agents.macro.invalid', 'Ada'),
        user('u4', 'bo@example.com', 'bo@example.com'),
        user('u5', 'cy@example.com', null),
      ])
    ).toEqual([
      { id: 'u1', email: 'ana@example.com', name: 'Ana Lopez' },
      { id: 'u4', email: 'bo@example.com', name: undefined },
      { id: 'u5', email: 'cy@example.com', name: undefined },
    ]);
  });
});

describe('toEmailSearchLabels', () => {
  it('lists tags, then the inboxes’ own labels, leaving out system labels', () => {
    expect(
      toEmailSearchLabels(
        [{ label: 'Clients' }],
        [
          { name: 'INBOX', type: ApiLabelType.System },
          { name: 'Travel', type: ApiLabelType.User },
        ]
      )
    ).toEqual([
      { name: 'Clients', kind: 'tag' },
      { name: 'Travel', kind: 'label' },
    ]);
  });
});

describe('createEmailSearchPeople', () => {
  it('shows automated senders in Mail search operators while composer recipient sources hide them', async () => {
    vi.useFakeTimers();
    try {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false } },
      });
      const contacts = [
        {
          id: 'macro|noreply@example.com',
          email: 'noreply@example.com',
          name: 'Build Alerts',
        },
        {
          id: 'macro|notifications@example.com',
          email: 'notifications@example.com',
          name: 'Issue Notifications',
        },
        {
          id: 'macro|nora@example.com',
          email: 'nora@example.com',
          name: 'Nora Diaz',
        },
      ];
      let lastPolicy: unknown;
      const reader: typeof readContactDirectory = vi.fn(
        async (_viewer, _host, request): Promise<ContactDirectoryPage> => {
          lastPolicy = request.policy;
          return {
            users: contacts,
            query: request.query,
            source: 'cache',
            sync: 'snapshot',
            offline: false,
            nextCursor: null,
          };
        }
      );

      let dispose!: () => void;
      let searchPeople!: ReturnType<typeof createEmailSearchPeople>;
      let composerItems!: ReturnType<
        typeof createContactRecipientSource
      >['items'];
      createRoot((cleanup) => {
        dispose = cleanup;
        const [search] = createSignal('from:no');
        const [composerSearch] = createSignal('no');
        function Harness() {
          searchPeople = createEmailSearchPeople(
            search,
            () => true,
            (input, options) =>
              createContactRecipientSource(
                () => ({ userId: 'macro|viewer@example.com' }),
                input,
                () => false,
                reader,
                undefined,
                {
                  affinityProfile: 'email',
                  matchLocalPart: true,
                  excludeAutomated: options?.excludeAutomated ?? true,
                }
              ),
            (options) =>
              createEmailSearchCorrespondents({
                account: () => ({
                  userId: 'macro|viewer@example.com',
                  session: 1,
                }),
                ...options,
                fetcher: async () => [],
                enforceSessionAccount: false,
              })
          );
          composerItems = createContactRecipientSource(
            () => ({ userId: 'macro|viewer@example.com' }),
            {
              search: composerSearch,
              enabled: () => true,
              selfId: () => 'macro|viewer@example.com',
              includeSelf: () => false,
            },
            () => false,
            reader,
            undefined,
            {
              affinityProfile: 'email',
              matchLocalPart: true,
              excludeAutomated: true,
            }
          ).items;
          return null;
        }
        createComponent(QueryClientProvider, {
          client: queryClient,
          get children() {
            return createComponent(Harness, {});
          },
        });
      });

      await vi.advanceTimersByTimeAsync(250);
      expect(searchPeople().map((p) => p.email)).toEqual([
        'noreply@example.com',
        'notifications@example.com',
        'nora@example.com',
      ]);
      expect(composerItems().map((item) => item.data.email)).toEqual([
        'nora@example.com',
      ]);
      expect(lastPolicy).toBeDefined();
      dispose();
      queryClient.clear();
    } finally {
      vi.useRealTimers();
    }
  });

  it('merges mail correspondents not stored in contacts for from: and to: while keeping zero-mail local people and skipping plain words', async () => {
    vi.useFakeTimers();
    try {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false } },
      });
      const localContacts = [
        {
          id: 'macro|teammate@example.com',
          email: 'teammate@example.com',
          name: 'Receipt Approver',
        },
      ];
      const reader: typeof readContactDirectory = vi.fn(
        async (_viewer, _host, request): Promise<ContactDirectoryPage> => ({
          users: localContacts,
          query: request.query,
          source: 'cache',
          sync: 'snapshot',
          offline: false,
          nextCursor: null,
        })
      );

      const serverCalls: { operator: string; query: string }[] = [];
      const fetcher: FetchEmailCorrespondents = vi.fn(async (request) => {
        serverCalls.push({ operator: request.operator, query: request.query });
        return [
          { email: 'receipts@example.com', name: 'Billing Receipts' },
          { email: 'updates@example.com', name: null },
          { email: 'teammate@example.com', name: null },
        ];
      });

      let dispose!: () => void;
      let searchPeople!: ReturnType<typeof createEmailSearchPeople>;
      let setSearch!: (next: string) => void;
      createRoot((cleanup) => {
        dispose = cleanup;
        const [search, updateSearch] = createSignal('receipt');
        setSearch = updateSearch;
        function Harness() {
          searchPeople = createEmailSearchPeople(
            search,
            () => true,
            (input, options) =>
              createContactRecipientSource(
                () => ({ userId: 'macro|viewer@example.com' }),
                input,
                () => false,
                reader,
                undefined,
                {
                  affinityProfile: 'email',
                  matchLocalPart: true,
                  excludeAutomated: options?.excludeAutomated ?? true,
                }
              ),
            (options) =>
              createEmailSearchCorrespondents({
                account: () => ({
                  userId: 'macro|viewer@example.com',
                  session: 1,
                }),
                ...options,
                fetcher,
                enforceSessionAccount: false,
              })
          );
          return null;
        }
        createComponent(QueryClientProvider, {
          client: queryClient,
          get children() {
            return createComponent(Harness, {});
          },
        });
      });

      // Plain words keep pure local people behavior and never hit the server.
      await vi.advanceTimersByTimeAsync(250);
      expect(serverCalls).toEqual([]);
      expect(searchPeople()).toEqual([
        {
          id: 'macro|teammate@example.com',
          email: 'teammate@example.com',
          name: 'Receipt Approver',
        },
      ]);

      // Empty or 1-2 character `from:` queries stay on local people without hitting the server.
      for (const shortQuery of [
        'from:',
        'from:r',
        'from:re',
        'from:@c',
        'from:@co',
        'from:a b c',
      ]) {
        setSearch(shortQuery);
        await vi.advanceTimersByTimeAsync(250);
      }
      expect(serverCalls).toEqual([]);

      // `from:rec` queries the server, ranks automated senders not in contacts first,
      // and preserves zero-mail local contacts + their display names.
      setSearch('from:rec');
      await vi.advanceTimersByTimeAsync(250);
      expect(serverCalls).toEqual([{ operator: 'from', query: 'rec' }]);
      expect(searchPeople()).toEqual([
        {
          id: 'macro|receipts@example.com',
          email: 'receipts@example.com',
          name: 'Billing Receipts',
        },
        {
          id: 'macro|updates@example.com',
          email: 'updates@example.com',
          name: undefined,
        },
        {
          id: 'macro|teammate@example.com',
          email: 'teammate@example.com',
          name: 'Receipt Approver',
        },
      ]);

      // `-to:upd` also fires for negated `to:` operators.
      setSearch('-to:upd');
      await vi.advanceTimersByTimeAsync(250);
      expect(serverCalls).toEqual([
        { operator: 'from', query: 'rec' },
        { operator: 'to', query: 'upd' },
      ]);

      dispose();
      queryClient.clear();
    } finally {
      vi.useRealTimers();
    }
  });

  it('debounces rapid keystrokes and immediately aborts the previous in-flight request', async () => {
    vi.useFakeTimers();
    try {
      const queryClient = new QueryClient({
        defaultOptions: { queries: { retry: false } },
      });
      const calls: { query: string; signal: AbortSignal }[] = [];
      const fetcher: FetchEmailCorrespondents = vi.fn((request, signal) => {
        calls.push({ query: request.query, signal });
        return new Promise<readonly EmailCorrespondentSuggestion[]>(
          (resolve, reject) => {
            signal.addEventListener('abort', () => {
              reject(
                signal.reason ?? new DOMException('Aborted', 'AbortError')
              );
            });
            if (request.query === 'receipts') {
              setTimeout(
                () =>
                  resolve([
                    { email: 'receipts@example.com', name: 'Billing Receipts' },
                  ]),
                50
              );
            }
          }
        );
      });

      const emptyReader: typeof readContactDirectory = async (
        _viewer,
        _host,
        request
      ): Promise<ContactDirectoryPage> => ({
        users: [],
        query: request.query,
        source: 'cache',
        sync: 'snapshot',
        offline: false,
        nextCursor: null,
      });

      let dispose!: () => void;
      let searchPeople!: ReturnType<typeof createEmailSearchPeople>;
      let setSearch!: (next: string) => void;
      createRoot((cleanup) => {
        dispose = cleanup;
        const [search, updateSearch] = createSignal('from:rec');
        setSearch = updateSearch;
        function Harness() {
          searchPeople = createEmailSearchPeople(
            search,
            () => true,
            (input, options) =>
              createContactRecipientSource(
                () => ({ userId: 'macro|viewer@example.com' }),
                input,
                () => false,
                emptyReader,
                undefined,
                {
                  affinityProfile: 'email',
                  matchLocalPart: true,
                  excludeAutomated: options?.excludeAutomated ?? true,
                }
              ),
            (options) =>
              createEmailSearchCorrespondents({
                account: () => ({
                  userId: 'macro|viewer@example.com',
                  session: 1,
                }),
                ...options,
                fetcher,
                enforceSessionAccount: false,
              })
          );
          return null;
        }
        createComponent(QueryClientProvider, {
          client: queryClient,
          get children() {
            return createComponent(Harness, {});
          },
        });
      });

      // Settle `from:rec` so its HTTP call starts and stays in flight.
      await vi.advanceTimersByTimeAsync(160);
      expect(calls).toHaveLength(1);
      expect(calls[0]?.query).toBe('rec');
      expect(calls[0]?.signal.aborted).toBe(false);

      // Next keystroke (`from:rece`) aborts `rec` immediately before the 150ms debounce elapses.
      setSearch('from:rece');
      await vi.advanceTimersByTimeAsync(20);
      expect(calls[0]?.signal.aborted).toBe(true);
      expect(calls).toHaveLength(1);

      // Rapid typing (`from:recei` -> `from:receip` -> `from:receipts`) fires no intermediate requests.
      setSearch('from:recei');
      await vi.advanceTimersByTimeAsync(30);
      setSearch('from:receip');
      await vi.advanceTimersByTimeAsync(30);
      setSearch('from:receipts');
      await vi.advanceTimersByTimeAsync(100);
      expect(calls).toHaveLength(1);

      // Once settled at 150ms + 50ms server latency, `receipts` resolves cleanly.
      await vi.advanceTimersByTimeAsync(110);
      expect(calls).toHaveLength(2);
      expect(calls[1]?.query).toBe('receipts');
      expect(calls[1]?.signal.aborted).toBe(false);
      expect(searchPeople()).toEqual([
        {
          id: 'macro|receipts@example.com',
          email: 'receipts@example.com',
          name: 'Billing Receipts',
        },
      ]);

      dispose();
      queryClient.clear();
    } finally {
      vi.useRealTimers();
    }
  });

  it('enforces the 3-character minimum gate while allowing anchored hr@ and no-r queries', () => {
    for (const shortQuery of [
      '',
      's',
      'st',
      '@a',
      '@co',
      'a@',
      'a@b',
      'a b',
      'a b c',
      'co uk',
    ]) {
      expect(hasMinCorrespondentQueryLength(shortQuery)).toBe(false);
    }
    for (const allowedQuery of [
      'rec',
      'receipts',
      'no-r',
      'noreply',
      'hr@',
      'a@bc',
      '@str',
      '@stripe.com',
      'Acme B',
    ]) {
      expect(hasMinCorrespondentQueryLength(allowedQuery)).toBe(true);
    }
  });
});
