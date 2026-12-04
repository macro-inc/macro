import { networkRevalidationExchange } from '@graphql-cache/exchange/network-revalidation-exchange';
import { normalizedCacheExchange } from '@graphql-cache/exchange/normalized-cache-exchange';
import { optimisticResolversExchange } from '@graphql-cache/exchange/optimistic-resolvers';
import { createCacheSessionExchange } from '@graphql-cache/exchange/session-exchange';
import { soupOptimisticResolvers } from '@queries/optimistic-resolvers';
import type { PasswordVaultUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { shouldRetryGraphqlMutation } from '@service-storage/graphql-mutation-retry';
import {
  type Client,
  createClient,
  type Exchange,
  getOperationName,
  makeErrorResult,
  makeResult,
  type Operation,
  type OperationResult,
} from '@urql/core';
import {
  buildSchema,
  getNamedType,
  parse,
  TypeInfo,
  visit,
  visitWithTypeInfo,
} from 'graphql';
import { ok } from 'neverthrow';
import { createComponent, createRoot } from 'solid-js';
import { match } from 'ts-pattern';
import { afterEach, expect, it, vi } from 'vitest';
import {
  filter,
  fromPromise,
  fromValue,
  makeSubject,
  merge,
  mergeMap,
  pipe,
  share,
  takeUntil,
} from 'wonka';
import schemaSource from '../../../../../../static_assets/schema.graphql?raw';
import { PasswordsProvider } from '../context/passwords-context';
import {
  folderSubtree,
  type PasswordFolder,
  type PasswordGrant,
  type PasswordItem,
} from '../core/types';
import { graphqlPasswordKind } from '../graphql/kinds';
import { createVault, type VaultController } from '../primitives/vault';
import { createGraphqlVaultMetadata } from '../queries/vault-metadata';
import {
  createFakePasswordSource,
  type FakePasswordSource,
} from './fake-source';
import { FIXTURE_SCOPE, noImport } from './fixture-scope';
import { createMemoryCacheHost } from './memory-cache-host';

const VAULT_ID = 'fixture-team';
const VIEWER_ID = 'macro|owner@example.test';
const SCHEMA = buildSchema(schemaSource);
const SENTINEL = {
  username: 'sentinel-username-7f3a',
  password: 'sentinel-password-7f3a',
  notes: 'sentinel-note-7f3a',
  field: 'sentinel-field-7f3a',
  seed: 'SENTINELSEEDSEVENFTHREEA',
  code: 'sentinel-code-7f3a',
};
const SENTINELS = Object.values(SENTINEL);
/** Keys a secret would travel under; none may appear in what the cache keeps. */
const SECRET_KEY =
  /^(password|values?|secret|seed|totp|totpSeed|totpKey|key|username|notes|fields|code)$/i;

type VaultUpdates = PasswordVaultUpdatesSubscription['passwordVaultUpdates'];

let dispose: (() => void) | undefined;
let lifetime = new AbortController();
afterEach(() => {
  dispose?.();
  dispose = undefined;
  lifetime.abort();
  lifetime = new AbortController();
  vi.useRealTimers();
});

/**
 * An item as the server answers it, with secrets a broken server could add:
 * fields no vault document selects, which the cache must never keep.
 */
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
    creatorId: VIEWER_ID,
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
    lastUsedAt: item.lastUsedAt,
    username: SENTINEL.username,
    password: SENTINEL.password,
    notes: SENTINEL.notes,
    totpSeed: SENTINEL.seed,
    values: { password: SENTINEL.password, fields: [SENTINEL.field] },
  };
}

function folderFields(folder: PasswordFolder) {
  return {
    __typename: 'PasswordFolder' as const,
    vaultId: VAULT_ID,
    ...folder,
  };
}

function deletion(graphqlTypeName: string, entityId: string) {
  return {
    __typename: 'GraphqlCacheDeletion' as const,
    graphqlTypeName,
    entityId,
  };
}

function grantOf(input: unknown): PasswordGrant {
  const grant = input as {
    kind: string;
    granteeId: string;
    permission: string;
  };
  return {
    kind: grant.kind === 'TEAM' ? 'team' : 'user',
    id: grant.granteeId,
    permission: grant.permission === 'EDIT' ? 'edit' : 'view',
  };
}

type Stream = {
  operation: Operation;
  openedAt: number;
  tornDown: boolean;
  /** Ends the stream as a server closing it does. */
  end(): void;
  fail(): void;
};

/**
 * A GraphQL server over the fake vault's state: items from the REST source,
 * folders of its own. It answers every item with the poisoned fields above,
 * fails every request while `offline`, and keeps each updates stream it opened.
 */
function createFakeGraphqlServer(
  source: FakePasswordSource,
  folders: PasswordFolder[] = []
) {
  const operations: Operation[] = [];
  const streams: Stream[] = [];
  const state = { offline: false, folders };
  const answerItem = async (id: unknown) => {
    const item = (await source.list()).find((entry) => entry.id === id);
    return item ? itemFields(item) : null;
  };

  async function answer(operation: Operation): Promise<OperationResult> {
    if (state.offline)
      return makeErrorResult(operation, new TypeError('Failed to fetch'));
    const variables = operation.variables as Record<string, unknown>;
    const items = await source.list();
    const vault = (fields: Record<string, unknown>) => ({
      user: {
        id: VIEWER_ID,
        passwordVault: { __typename: 'PasswordVault', id: VAULT_ID, ...fields },
      },
    });
    const data = await match(getOperationName(operation.query))
      .with('PasswordVaultMetadata', async () =>
        vault({
          items: { items: items.map(itemFields), nextCursor: null },
          folders: state.folders.map(folderFields),
        })
      )
      .with('PasswordVaultItemMetadata', async () =>
        vault({ item: await answerItem(variables.itemId) })
      )
      .with('SetPasswordItemFavorite', async () => {
        await source.metadata.setFavorite(
          String(variables.itemId),
          variables.favorite === true
        );
        return { setPasswordItemFavorite: await answerItem(variables.itemId) };
      })
      .with('SharePasswordItem', async () => {
        const grants = Array.isArray(variables.grants) ? variables.grants : [];
        await source.metadata.share(
          String(variables.itemId),
          grants.map(grantOf)
        );
        return { sharePasswordItem: await answerItem(variables.itemId) };
      })
      .with('DeletePasswordItem', async () => {
        await source.metadata.remove(String(variables.itemId));
        return {
          deletePasswordItem: deletion(
            'PasswordItem',
            String(variables.itemId)
          ),
        };
      })
      .with('CreatePasswordFolder', async () => {
        const folder = {
          id: String(variables.id),
          name: String(variables.name),
          parentId: (variables.parentId as string | null) ?? null,
        };
        state.folders = [...state.folders, folder];
        return { createPasswordFolder: folderFields(folder) };
      })
      .with('DeletePasswordFolder', async () => {
        const removed = folderSubtree(
          state.folders,
          String(variables.folderId)
        );
        state.folders = state.folders.filter(({ id }) => !removed.has(id));
        const unfiled = items.filter(
          (item) => item.folderId !== null && removed.has(item.folderId)
        );
        for (const item of unfiled) await source.metadata.move(item, null);
        return {
          deletePasswordFolder: {
            folders: [...removed].map((id) => deletion('PasswordFolder', id)),
            unfiledItemIds: unfiled.map(({ id }) => id),
          },
        };
      })
      .otherwise(async (name) => {
        throw new Error(`The fake server does not answer ${name}`);
      });
    return makeResult(operation, { data });
  }

  function open(operation: Operation) {
    const frames = makeSubject<OperationResult>();
    // A subscription's results carry `hasNext` until the last one.
    const frame = (payload: VaultUpdates): OperationResult =>
      makeResult(operation, { data: { passwordVaultUpdates: payload } });
    const stream: Stream = {
      operation,
      openedAt: Date.now(),
      tornDown: false,
      end: () =>
        frames.next(makeResult(operation, { data: undefined, hasNext: false })),
      fail: () =>
        frames.next(makeErrorResult(operation, new Error('stream failed'))),
    };
    streams.push(stream);
    // The first frame is empty: the stream listens.
    return {
      stream,
      source: merge([fromValue(frame([])), frames.source]),
      frame,
      frames,
    };
  }
  const opened = new Map<number, ReturnType<typeof open>>();

  const exchange: Exchange = () => (incoming) => {
    const operations$ = pipe(incoming, share);
    return pipe(
      operations$,
      filter((operation) => {
        if (operation.kind !== 'teardown') return true;
        const stream = opened.get(operation.key);
        if (stream) stream.stream.tornDown = true;
        return false;
      }),
      mergeMap((operation) => {
        operations.push(operation);
        if (operation.kind !== 'subscription')
          return fromPromise(answer(operation));
        const stream = open(operation);
        opened.set(operation.key, stream);
        return pipe(
          stream.source,
          takeUntil(
            pipe(
              operations$,
              filter(
                ({ kind, key }) => kind === 'teardown' && key === operation.key
              )
            )
          )
        );
      })
    );
  };

  return {
    exchange,
    state,
    operations,
    streams,
    /** The latest stream, which the follower reads now. */
    stream: () => {
      const stream = streams.at(-1);
      if (!stream) throw new Error('No updates stream opened');
      return stream;
    },
    push(payload: VaultUpdates) {
      for (const { stream, frame, frames } of opened.values())
        if (!stream.tornDown) frames.next(frame(payload));
    },
    reads: (name: string) =>
      operations.filter(
        (operation) => getOperationName(operation.query) === name
      ),
  };
}

type FakeGraphqlServer = ReturnType<typeof createFakeGraphqlServer>;

/** A client without the cache: what the follower tests need. */
function plainClient(server: FakeGraphqlServer): Client {
  return createClient({
    url: 'http://localhost/graphql',
    exchanges: [server.exchange],
  });
}

/**
 * A client composed as `graphql-soup.ts` composes the app's, over the cache
 * and its optimistic queue, with an in-memory engine to inspect.
 */
function cachedClient(server: FakeGraphqlServer) {
  const host = createMemoryCacheHost(SCHEMA);
  const client = createClient({
    url: 'http://localhost/graphql',
    exchanges: [
      createCacheSessionExchange(lifetime.signal),
      optimisticResolversExchange(soupOptimisticResolvers),
      networkRevalidationExchange(() => host.disabled === true),
      normalizedCacheExchange(host, {
        signal: lifetime.signal,
        extractIdentity: (data) =>
          (data as { user?: { id?: string } } | undefined)?.user?.id,
        shouldRetryMutation: shouldRetryGraphqlMutation,
      }),
      server.exchange,
    ],
  });
  return { client, host };
}

function mountMetadata(client: Client) {
  return createRoot((done) => {
    dispose = done;
    return createGraphqlVaultMetadata(client, VAULT_ID);
  });
}

function mountVault(source: FakePasswordSource, client: Client) {
  let vault: VaultController | undefined;
  createRoot((done) => {
    dispose = done;
    const metadata = createGraphqlVaultMetadata(client, VAULT_ID);
    createComponent(PasswordsProvider, {
      value: {
        scope: FIXTURE_SCOPE,
        source,
        metadata,
        recipients: () => [],
        recipientsLoading: () => false,
        recipientsError: () => false,
        writeClipboard: async () => {},
        displayName: (accountId: string) => accountId,
        ...noImport(),
      },
      get children() {
        vault = createVault();
        return null;
      },
    });
  });
  if (!vault) throw new Error('Fixture vault missing');
  return vault;
}

function seedItem(id: string, name: string, folderId: string | null) {
  return {
    item: {
      id,
      teamId: VAULT_ID,
      name,
      kind: 'login' as const,
      url: '',
      folderId,
      favorite: false,
      version: 1,
      hasTotp: false,
      shared: false,
      shareCount: 0,
      sharedWithTeam: true,
      canManage: true,
      canEdit: true,
      credentialUse: null,
      createdAt: '2026-11-01T00:00:00Z',
      updatedAt: '2026-11-01T00:00:00Z',
      lastUsedAt: null,
    },
    values: { username: '', password: '', notes: '', fields: [] },
  };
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

const ITEM_A = '019a0000-0000-7000-8000-00000000000a';
const ITEM_B = '019a0000-0000-7000-8000-00000000000b';
const PARENT = '019a0000-0000-7000-8000-0000000000f1';
const CHILD = '019a0000-0000-7000-8000-0000000000f2';

it('keeps no value, seed or code in the cache or its persisted queue', async () => {
  const source = createFakePasswordSource();
  source.totp = async () =>
    ok({
      code: SENTINEL.code,
      validUntil: new Date(Date.now() + 30_000).toISOString(),
      period: 30,
    });
  const server = createFakeGraphqlServer(source);
  const { client, host } = cachedClient(server);
  const vault = mountVault(source, client);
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
      username: SENTINEL.username,
      password: SENTINEL.password,
      notes: SENTINEL.notes,
      fields: [{ label: 'PIN', value: SENTINEL.field }],
    },
  });
  vault.setDraftTotpKey(key, SENTINEL.seed);
  await vault.save(key);
  await vi.waitFor(() =>
    expect(vault.selected()?.name).toBe('Production database')
  );
  const saved = vault.selected();
  if (!saved) throw new Error('Saved item not selected');
  await vault.reveal();
  expect(vault.values()?.password).toBe(SENTINEL.password);
  await vault.copy();
  await vault.copyUsername();
  await vault.loadCode();
  expect(vault.code()?.code).toBe(SENTINEL.code);
  await vault.toggleFavorite(saved);
  await vault.share([{ kind: 'team', id: VAULT_ID, permission: 'view' }]);
  await vi.waitFor(() => expect(vault.selected()?.favorite).toBe(true));

  // Offline, a write waits in the persisted queue.
  server.state.offline = true;
  const starred = vault.selected();
  if (!starred) throw new Error('Saved item not selected');
  await vault.toggleFavorite(starred);
  await vault.createFolder('Infrastructure', null);
  expect(host.queue().map(({ operationName }) => operationName)).toEqual([
    'SetPasswordItemFavorite',
    'CreatePasswordFolder',
  ]);

  // The cache holds the item, by GraphQL, and every write went through it.
  const records = host.records();
  expect(records[`PasswordItem:${saved.id}`]).toMatchObject({
    name: 'Production database',
  });
  expect(host.everQueued().map(({ operationName }) => operationName)).toEqual([
    'SetPasswordItemFavorite',
    'SharePasswordItem',
    'SetPasswordItemFavorite',
    'CreatePasswordFolder',
  ]);

  const kept = { records, queue: host.everQueued() };
  const text = JSON.stringify(kept);
  for (const sentinel of SENTINELS) expect(text).not.toContain(sentinel);
  expect(keysOf(kept).filter((name) => SECRET_KEY.test(name))).toEqual([]);
});

it('selects only item and folder metadata in the vault documents', () => {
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
    const typeInfo = new TypeInfo(SCHEMA);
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
  const server = createFakeGraphqlServer(source);
  const vault = mountVault(source, plainClient(server));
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
