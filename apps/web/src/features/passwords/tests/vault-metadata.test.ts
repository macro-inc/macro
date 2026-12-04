import { optimisticContextOf } from '@graphql-cache/exchange/optimistic';
import type { PasswordVaultUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import {
  createClient,
  type Exchange,
  makeResult,
  type Operation,
} from '@urql/core';
import {
  buildSchema,
  getNamedType,
  getOperationAST,
  Kind,
  parse,
  print,
  TypeInfo,
  visit,
  visitWithTypeInfo,
} from 'graphql';
import { ok } from 'neverthrow';
import { createComponent, createRoot } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  filter,
  fromPromise,
  fromValue,
  makeSubject,
  merge,
  mergeMap,
  pipe,
} from 'wonka';
import schemaSource from '../../../../../../static_assets/schema.graphql?raw';
import { PasswordsProvider } from '../context/passwords-context';
import type { PasswordItem } from '../core/types';
import { graphqlPasswordKind } from '../graphql/kinds';
import { createVault, type VaultController } from '../primitives/vault';
import { createGraphqlVaultMetadata } from '../queries/vault-metadata';
import {
  createFakePasswordSource,
  type FakePasswordSource,
} from './fake-source';
import { FIXTURE_SCOPE, noImport } from './fixture-scope';

const VAULT_ID = 'fixture-team';
const SENTINELS = [
  'sentinel-username-7f3a',
  'sentinel-password-7f3a',
  'sentinel-note-7f3a',
  'sentinel-field-7f3a',
  'SENTINELSEEDSEVENFTHREEA',
  'sentinel-code-7f3a',
];
/** Keys a secret would travel under; none may appear in what the cache keeps. */
const SECRET_KEY =
  /^(password|values?|secret|seed|totp|totpKey|key|username|notes|fields|code)$/i;

type VaultUpdates = PasswordVaultUpdatesSubscription['passwordVaultUpdates'];

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

function itemFields(item: PasswordItem) {
  return {
    __typename: 'PasswordItem' as const,
    id: item.id,
    vaultId: VAULT_ID,
    name: item.name,
    kind: graphqlPasswordKind(item.kind),
    url: item.url,
    folderId: item.folderId,
    favorite: item.favorite,
    version: item.version,
    hasTotp: item.hasTotp,
    shared: item.shared,
    shareCount: item.shareCount,
    sharedWithTeam: item.sharedWithTeam,
    canManage: item.canManage,
    canEdit: item.canEdit,
    credentialUse: null,
    creatorId: 'macro|owner@example.test',
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
    lastUsedAt: item.lastUsedAt,
  };
}

/**
 * A GraphQL server over the fake vault's state, recording every operation the
 * client sends: what a durable queue would keep on the device.
 */
function createFakeGraphqlServer(source: FakePasswordSource) {
  const operations: Operation[] = [];
  const updates = makeSubject<VaultUpdates>();
  async function answer(operation: Operation) {
    const name = getOperationAST(operation.query)?.name?.value;
    const items = await source.list();
    const variables = operation.variables as Record<string, unknown>;
    const item = items.find(({ id }) => id === variables.itemId);
    const data = (() => {
      if (name === 'PasswordVaultMetadata')
        return {
          user: {
            id: 'macro|owner@example.test',
            passwordVault: {
              __typename: 'PasswordVault',
              id: VAULT_ID,
              items: { items: items.map(itemFields), nextCursor: null },
              folders: [],
            },
          },
        };
      if (name === 'PasswordVaultItemMetadata')
        return {
          user: {
            id: 'macro|owner@example.test',
            passwordVault: {
              __typename: 'PasswordVault',
              id: VAULT_ID,
              item: item ? itemFields(item) : null,
            },
          },
        };
      const field = operation.query.definitions.flatMap((definition) =>
        definition.kind === Kind.OPERATION_DEFINITION
          ? definition.selectionSet.selections
          : []
      )[0];
      const fieldName = field?.kind === Kind.FIELD ? field.name.value : 'none';
      return { [fieldName]: item ? itemFields(item) : null };
    })();
    return makeResult(operation, { data });
  }
  const exchange: Exchange = () => (operations$) =>
    pipe(
      operations$,
      filter((operation) => operation.kind !== 'teardown'),
      mergeMap((operation) => {
        operations.push(operation);
        if (operation.kind === 'subscription')
          return pipe(
            merge([fromValue<VaultUpdates>([]), updates.source]),
            mergeMap((payload) =>
              fromValue(
                makeResult(operation, {
                  data: { passwordVaultUpdates: payload },
                })
              )
            )
          );
        return fromPromise(answer(operation));
      })
    );
  return {
    client: createClient({
      url: 'http://localhost/graphql',
      exchanges: [exchange],
    }),
    operations,
    push: (payload: VaultUpdates) => updates.next(payload),
    reads: (name: string) =>
      operations.filter(
        (operation) => getOperationAST(operation.query)?.name?.value === name
      ),
  };
}

function mount(source: FakePasswordSource) {
  const server = createFakeGraphqlServer(source);
  let vault: VaultController | undefined;
  let metadata: ReturnType<typeof createGraphqlVaultMetadata> | undefined;
  createRoot((done) => {
    dispose = done;
    metadata = createGraphqlVaultMetadata(server.client, VAULT_ID);
    const value = {
      scope: FIXTURE_SCOPE,
      source,
      metadata,
      recipients: () => [],
      recipientsLoading: () => false,
      recipientsError: () => false,
      writeClipboard: async () => {},
      displayName: (accountId: string) => accountId,
      ...noImport(),
    };
    createComponent(PasswordsProvider, {
      value,
      get children() {
        vault = createVault();
        return null;
      },
    });
  });
  if (!vault || !metadata) throw new Error('Fixture vault missing');
  return { vault, metadata, server };
}

/** Every key in a JSON-like value, at any depth. */
function keysOf(value: unknown): string[] {
  if (Array.isArray(value)) return value.flatMap(keysOf);
  if (value === null || typeof value !== 'object') return [];
  return Object.entries(value).flatMap(([key, nested]) => [
    key,
    ...keysOf(nested),
  ]);
}

it('never sends or keeps a value, seed or code through the cache', async () => {
  const source = createFakePasswordSource();
  source.totp = async () =>
    ok({
      code: 'sentinel-code-7f3a',
      validUntil: new Date(Date.now() + 30_000).toISOString(),
      period: 30,
    });
  const { vault, metadata, server } = mount(source);
  await vi.waitFor(() => expect(vault.itemsPending()).toBe(false));

  const key = vault.createItem('login', null);
  vault.updateDraft(key, {
    name: 'Production database',
    kind: 'login',
    url: '',
    folderId: null,
    favorite: false,
    private: false,
    values: {
      username: 'sentinel-username-7f3a',
      password: 'sentinel-password-7f3a',
      notes: 'sentinel-note-7f3a',
      fields: [{ label: 'PIN', value: 'sentinel-field-7f3a' }],
    },
  });
  vault.setDraftTotpKey(key, 'SENTINELSEEDSEVENFTHREEA');
  await vault.save(key);
  await vi.waitFor(() =>
    expect(vault.selected()?.name).toBe('Production database')
  );
  const saved = vault.selected();
  if (!saved) throw new Error('Saved item not selected');
  await vault.reveal();
  expect(vault.values()?.password).toBe('sentinel-password-7f3a');
  await vault.copy();
  await vault.copyUsername();
  await vault.loadCode();
  expect(vault.code()?.code).toBe('sentinel-code-7f3a');
  await vault.toggleFavorite(saved);
  await vault.share([{ kind: 'team', id: VAULT_ID, permission: 'view' }]);

  // The new item reached the cache through GraphQL reads, not REST answers.
  expect(server.reads('PasswordVaultMetadata').length).toBeGreaterThan(1);
  expect(server.reads('PasswordVaultItemMetadata').length).toBeGreaterThan(0);
  expect(server.reads('SetPasswordItemFavorite')).toHaveLength(1);

  // What the queue persists: documents, variables and optimistic answers.
  const sent = server.operations.map((operation) => ({
    document: print(operation.query),
    variables: operation.variables,
    optimistic: optimisticContextOf(operation)?.optimisticResponse,
  }));
  const kept = JSON.stringify({
    sent,
    items: metadata.items(),
    folders: metadata.folders(),
  });
  for (const sentinel of SENTINELS) expect(kept).not.toContain(sentinel);
  expect(
    sent.flatMap(({ variables, optimistic }) =>
      keysOf([variables, optimistic]).filter((name) => SECRET_KEY.test(name))
    )
  ).toEqual([]);
});

it('selects only item and folder metadata in the vault documents', () => {
  const schema = buildSchema(schemaSource);
  const allowed: Record<string, readonly string[]> = {
    PasswordItem: [
      '__typename',
      'id',
      'vaultId',
      'name',
      'kind',
      'url',
      'folderId',
      'favorite',
      'version',
      'hasTotp',
      'shared',
      'shareCount',
      'sharedWithTeam',
      'canManage',
      'canEdit',
      'credentialUse',
      'creatorId',
      'createdAt',
      'updatedAt',
      'lastUsedAt',
      'canGrantToAgent',
    ],
    PasswordCredentialUse: ['hosts', 'scheme', 'header'],
    PasswordFolder: ['__typename', 'id', 'vaultId', 'name', 'parentId'],
  };
  const documents = Object.values(
    import.meta.glob('../graphql/*.graphql', {
      query: '?raw',
      import: 'default',
      eager: true,
    })
  );
  expect(documents.length).toBeGreaterThan(1);
  const outside: string[] = [];
  for (const document of documents) {
    const typeInfo = new TypeInfo(schema);
    visit(
      parse(String(document)),
      visitWithTypeInfo(typeInfo, {
        Field(node) {
          const parent = typeInfo.getParentType();
          if (!parent) return;
          const typeName = getNamedType(parent).name;
          const fields = allowed[typeName];
          if (fields && !fields.includes(node.name.value))
            outside.push(`${typeName}.${node.name.value}`);
        },
      })
    );
  }
  expect(outside).toEqual([]);
});

it('reads the list once the updates stream listens, and again for an item it does not hold', async () => {
  const source = createFakePasswordSource();
  const { vault, server } = mount(source);
  await vi.waitFor(() => expect(vault.itemsPending()).toBe(false));
  // The first read, and one after the stream's empty "listening" payload.
  await vi.waitFor(() =>
    expect(server.reads('PasswordVaultMetadata').length).toBeGreaterThanOrEqual(
      2
    )
  );
  const before = server.reads('PasswordVaultMetadata').length;

  const created = await source.save(
    undefined,
    undefined,
    {
      name: 'Created elsewhere',
      kind: 'note',
      url: '',
      folderId: null,
      favorite: false,
      private: false,
      values: { username: '', password: '', notes: '', fields: [] },
    },
    '019a0000-0000-7000-8000-0000000000c1'
  );
  if (created.isErr()) throw new Error('Fixture save failed');
  server.push([itemFields(created.value)]);
  await vi.waitFor(() =>
    expect(vault.loadedItems().map((item) => item.id)).toEqual([
      created.value.id,
    ])
  );
  const afterNew = server.reads('PasswordVaultMetadata').length;
  expect(afterNew).toBeGreaterThan(before);

  // A change to an item the list holds needs no read: the cache has it.
  server.push([itemFields({ ...created.value, name: 'Renamed elsewhere' })]);
  expect(server.reads('PasswordVaultMetadata')).toHaveLength(afterNew);
});
