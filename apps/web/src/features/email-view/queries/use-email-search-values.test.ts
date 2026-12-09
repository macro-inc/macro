import type {
  ContactDirectoryPage,
  readContactDirectory,
} from '@queries/contacts/directory';
import { createContactRecipientSource } from '@queries/contacts/recipient-window';
import { ApiLabelType } from '@service-email/generated/schemas/apiLabelType';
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
              )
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
});
