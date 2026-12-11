import { UserContextProvider } from '@core/context/user';
import { ok } from 'neverthrow';
import { createComponent } from 'solid-js';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { authKeys } from '../auth/keys';
import { queryClient } from '../client';
import { useEmailLabelMutation } from './label-mutations';
import { formatLabelPath, nestLabels } from './nested-labels';
import { mountEmailMutation } from './tests/mutation';

const io = vi.hoisted(() => ({
  query: vi.fn(),
  createLabel: vi.fn(),
  deleteLabel: vi.fn(),
  records: new Set<string>(),
  failCache: false,
}));

vi.mock('@service-email/client', () => ({
  emailClient: { createLabel: io.createLabel, deleteLabel: io.deleteLabel },
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: () => undefined },
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query: io.query }),
  getGraphqlCacheHost: () => ({
    deleteRecords: async (keys: string[]) => {
      if (io.failCache) throw new Error('Cache unavailable');
      for (const key of keys) io.records.delete(key);
    },
  }),
}));

const named = (...names: string[]) => names.map((name) => ({ name }));
const paths = (...args: Parameters<typeof nestLabels>) =>
  nestLabels(...args).map(({ path }) => formatLabelPath(path));

describe('nestLabels', () => {
  test('puts Gmail children right after their parent', () => {
    expect(
      paths(
        named(
          'Finance/Receipts',
          'Customers/Larkspur',
          'Finance',
          'Customers-old',
          'Customers',
          'Finance/Invoices'
        ),
        'GMAIL'
      )
    ).toEqual([
      'Customers',
      'Customers / Larkspur',
      'Customers-old',
      'Finance',
      'Finance / Invoices',
      'Finance / Receipts',
    ]);
  });

  test('nests only under a Gmail label that exists', () => {
    expect(
      nestLabels(named('A/B/C', 'A', 'X/Y'), 'GMAIL').map(({ leaf, path }) => ({
        leaf,
        path,
      }))
    ).toEqual([
      { leaf: 'A', path: ['A'] },
      { leaf: 'B/C', path: ['A', 'B/C'] },
      { leaf: 'X/Y', path: ['X/Y'] },
    ]);
  });

  test.each(['OUTLOOK', 'IMAP'] as const)(
    'keeps a %s label with a slash whole',
    (provider) => {
      expect(paths(named('Board', 'Board/Minutes'), provider)).toEqual([
        'Board',
        'Board/Minutes',
      ]);
    }
  );
});

describe('label catalog persistence and writes', () => {
  beforeEach(() => {
    queryClient.clear();
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'viewer',
      authenticated: true,
    });
    io.query.mockReset();
    io.createLabel.mockReset().mockResolvedValue(
      ok({
        label: {
          id: 'created',
          link_id: 'inbox',
          name: 'Invoices',
          provider_label_id: 'Label_9',
          created_at: '2026-12-11T00:00:00Z',
        },
      })
    );
    io.deleteLabel.mockReset().mockResolvedValue(ok({}));
    io.records.clear();
    io.records.add('GraphqlSoupEmailLabel:label');
    io.records.add('GraphqlSoupEmailLabel:other');
    io.failCache = false;
  });
  afterEach(() => queryClient.clear());

  function mountLabels() {
    let mutation!: ReturnType<typeof useEmailLabelMutation>;
    mountEmailMutation(
      () =>
        createComponent(UserContextProvider, {
          get children() {
            mutation = useEmailLabelMutation();
            return null;
          },
        }),
      queryClient
    );
    return mutation;
  }

  test('reports the id of a created label so it can be applied next', async () => {
    const mutation = mountLabels();
    await expect(
      mutation.mutateAsync({
        kind: 'create',
        linkId: 'inbox',
        name: 'Invoices',
      })
    ).resolves.toEqual({ status: 'saved', labelId: 'created' });
    expect(io.createLabel).toHaveBeenCalledWith('inbox', {
      label_name: 'Invoices',
    });
  });

  test('removes only the accepted deletion from the local catalog', async () => {
    const mutation = mountLabels();
    await expect(
      mutation.mutateAsync({
        kind: 'delete',
        linkId: 'inbox',
        labelId: 'label',
      })
    ).resolves.toEqual({ status: 'saved' });
    expect([...io.records]).toEqual(['GraphqlSoupEmailLabel:other']);
  });

  test('keeps a replacement account catalog when an old deletion settles', async () => {
    io.deleteLabel.mockImplementation(async () => {
      queryClient.setQueryData(authKeys.userInfo.queryKey, {
        id: 'replacement',
        authenticated: true,
      });
      return ok({});
    });
    const mutation = mountLabels();
    await expect(
      mutation.mutateAsync({
        kind: 'delete',
        linkId: 'inbox',
        labelId: 'label',
      })
    ).resolves.toEqual({ status: 'saved' });
    expect([...io.records]).toEqual([
      'GraphqlSoupEmailLabel:label',
      'GraphqlSoupEmailLabel:other',
    ]);
  });

  test('keeps an accepted deletion successful when cache cleanup fails', async () => {
    io.failCache = true;
    const mutation = mountLabels();
    await expect(
      mutation.mutateAsync({
        kind: 'delete',
        linkId: 'inbox',
        labelId: 'label',
      })
    ).resolves.toEqual({ status: 'saved' });
    expect(io.records.has('GraphqlSoupEmailLabel:label')).toBe(true);
  });
});
