import { deepEqual } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import { querySnapshot } from '@graphql-cache/exchange/live-query';
import type { OptimisticResponse } from '@graphql-cache/exchange/optimistic';
import {
  executeOptimisticMutation,
  type OptimisticUpdate,
  optimisticMutationDispositionOf,
  prependUnique,
  remove,
  select,
  update,
} from '@graphql-cache/index';
import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { Telemetry } from '@macro-inc/observability';
import {
  ClearPasswordItemCredentialUseDocument,
  type ClearPasswordItemCredentialUseMutation,
  CreatePasswordFolderDocument,
  type CreatePasswordFolderMutation,
  DeletePasswordFolderDocument,
  type DeletePasswordFolderMutation,
  DeletePasswordItemDocument,
  type DeletePasswordItemMutation,
  MovePasswordFolderDocument,
  type MovePasswordFolderMutation,
  MovePasswordItemDocument,
  type MovePasswordItemMutation,
  type PasswordFolderFieldsFragment,
  type PasswordGrantInput,
  type PasswordItemFieldsFragment,
  PasswordVaultItemMetadataDocument,
  PasswordVaultMetadataDocument,
  type PasswordVaultMetadataQuery,
  PasswordVaultUpdatesDocument,
  type PasswordVaultUpdatesSubscription,
  RenamePasswordFolderDocument,
  type RenamePasswordFolderMutation,
  SetPasswordItemFavoriteDocument,
  type SetPasswordItemFavoriteMutation,
  SharePasswordItemDocument,
  type SharePasswordItemMutation,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import type {
  AnyVariables,
  Client,
  CombinedError,
  OperationResult,
} from '@urql/core';
import { err, ok } from 'neverthrow';
import { createMemo, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import { v5 as uuidv5, v7 as uuidv7 } from 'uuid';
import { onEnd, pipe, subscribe } from 'wonka';
import type {
  ConnectionProblem,
  PasswordFailure,
  PasswordResult,
  PasswordVaultMetadata,
  VaultRead,
} from '../context/passwords-context';
import {
  folderSubtree,
  type PasswordCredentialUse,
  type PasswordFolder,
  type PasswordGrant,
  type PasswordItem,
} from '../core/types';
import { passwordKindFromGraphql } from '../graphql/kinds';

/**
 * Items the vault list reads, as the REST list did. Paging past it is a
 * follow-up: a vault with more shows the first 500 by name.
 */
export const VAULT_ITEMS_LIMIT = 500;

/** Namespace of the queue keys that let a newer star of an item replace an older one. */
const FAVORITE_UUID_NAMESPACE = '6f1d2a8e-3c4b-4e5f-9a1b-2c3d4e5f6a7b';

/** Waits before reopening the updates stream, by consecutive failures. */
const RESUBSCRIBE_DELAYS_MS = [0, 1_000, 3_000, 10_000, 30_000];

/** A stream that listened this long before it ended was healthy, not failing. */
const HEALTHY_STREAM_MS = 60_000;

const ITEM_TYPENAME = 'PasswordItem';
const FOLDER_TYPENAME = 'PasswordFolder';

type VaultData = NonNullable<
  PasswordVaultMetadataQuery['user']['passwordVault']
>;
type VaultUpdate =
  PasswordVaultUpdatesSubscription['passwordVaultUpdates'][number];

/** A `DateTime` scalar, which codegen leaves `unknown`; the server sends RFC 3339 text. */
function dateTime(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function credentialUse(
  value: PasswordItemFieldsFragment['credentialUse']
): PasswordCredentialUse | null {
  if (!value) return null;
  const scheme = match(value.scheme)
    .returnType<PasswordCredentialUse['scheme'] | undefined>()
    .with('BEARER', () => 'bearer')
    .with('HEADER', () => ({ header: value.header ?? '' }))
    .exhaustive(() => undefined);
  return scheme ? { hosts: [...value.hosts], scheme } : null;
}

/** An item as the vault shows it; undefined for a kind this client does not know. */
export function passwordItemFromGraphql(
  item: PasswordItemFieldsFragment
): PasswordItem | undefined {
  const kind = passwordKindFromGraphql(item.kind);
  if (!kind) return undefined;
  return {
    id: item.id,
    teamId: item.vaultId,
    name: item.name,
    kind,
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
    credentialUse: credentialUse(item.credentialUse),
    createdAt: dateTime(item.createdAt),
    updatedAt: dateTime(item.updatedAt),
    lastUsedAt: item.lastUsedAt == null ? null : dateTime(item.lastUsedAt),
  };
}

function passwordFolder(folder: PasswordFolderFieldsFragment): PasswordFolder {
  return { id: folder.id, name: folder.name, parentId: folder.parentId };
}

function grantInput(grant: PasswordGrant): PasswordGrantInput {
  return {
    kind: grant.kind === 'team' ? 'TEAM' : 'USER',
    granteeId: grant.id,
    permission: grant.permission === 'edit' ? 'EDIT' : 'VIEW',
  };
}

function errorCode(error: CombinedError): string | undefined {
  for (const graphqlError of error.graphQLErrors) {
    const code = graphqlError.extensions?.code;
    if (typeof code === 'string') return code;
  }
  return undefined;
}

/** A refused or failed GraphQL call, as the vault's REST calls report it. */
export function passwordFailureFromGraphql(
  error: CombinedError
): PasswordFailure {
  const code = errorCode(error);
  if (code === undefined) return error.networkError ? 'unreachable' : 'failed';
  return (
    match(code)
      .returnType<PasswordFailure>()
      .with('FORBIDDEN', () => 'forbidden')
      .with('FOLDER_MISSING', () => 'folderMissing')
      .with('UNAVAILABLE', () => 'serviceUnavailable')
      .with('VAULT_NOT_PROVISIONED', () => 'notProvisioned')
      .with('VAULT_SETTING_UP', () => 'settingUp')
      .with('VAULT_SETUP_FAILED', 'VAULT_NEEDS_RECOVERY', () => 'vaultFailed')
      // NOT_FOUND, VERSION_CONFLICT, VAULT_BUSY (the queue already retried
      // it) and anything newer read as a plain failure, as on REST.
      .otherwise(() => 'failed')
  );
}

/** Why a list read failed, when it is the connection rather than a refusal. */
export function connectionProblemFromGraphql(
  error: CombinedError
): ConnectionProblem | undefined {
  const failure = passwordFailureFromGraphql(error);
  return failure === 'unreachable' || failure === 'serviceUnavailable'
    ? failure
    : undefined;
}

/**
 * Whether a payload of vault changes needs the list read again: the cache
 * updates the records it carries by itself, but a new item or folder is not in
 * the cached list, and a deletion must leave it.
 */
export function needsListRead(
  updates: readonly VaultUpdate[],
  known: { items: ReadonlySet<string>; folders: ReadonlySet<string> }
): boolean {
  return updates.some((update) =>
    match(update)
      .with({ __typename: 'PasswordItem' }, ({ id }) => !known.items.has(id))
      .with(
        { __typename: 'PasswordFolder' },
        ({ id }) => !known.folders.has(id)
      )
      .with(
        { __typename: 'GraphqlCacheDeletion' },
        ({ graphqlTypeName }) =>
          graphqlTypeName === ITEM_TYPENAME ||
          graphqlTypeName === FOLDER_TYPENAME
      )
      .with({ __typename: 'PasswordAgentAccessRequest' }, () => false)
      .exhaustive(() => false)
  );
}

/** The vault list read: one page of items and every folder, live from the cache. */
function createVaultListQuery(
  client: Client,
  vaultId: string,
  requestPolicy: 'cache-and-network' | 'cache-first' = 'cache-and-network'
) {
  return createLiveQuery(
    PasswordVaultMetadataDocument,
    () => ({ vaultId, limit: VAULT_ITEMS_LIMIT }),
    () => ({ client, requestPolicy })
  );
}

/** An item's name from the vault list, for screens that name items by id. */
export function createVaultItemNames(
  client: Client,
  vaultId: string
): (itemId: string) => string | undefined {
  // Cache first: when the vault view is open too, its read keeps this list
  // current, so the names never send a second read of the same list.
  const list = createVaultListQuery(client, vaultId, 'cache-first');
  return (itemId) =>
    list.data?.user.passwordVault?.items.items.find(
      (item) => item.id === itemId
    )?.name;
}

/** Whether a normalized cache keeps this tab's GraphQL reads current. */
export function hasLiveGraphqlCache(): boolean {
  const host = getGraphqlSoupCacheHost();
  return host !== undefined && host.disabled !== true;
}

/**
 * Read the vault list from the server, after a REST write created an item:
 * the cache keeps the list's rows current but learns of a new member only
 * from a read (or the vault's live updates, which may be down).
 */
export async function readVaultList(
  client: Client,
  vaultId: string
): Promise<void> {
  await Telemetry.span('passwords.vault.read', async (span) => {
    span.setAttr('passwords.vault_id', vaultId);
    const result = await client
      .query(
        PasswordVaultMetadataDocument,
        { vaultId, limit: VAULT_ITEMS_LIMIT },
        { requestPolicy: 'network-only' }
      )
      .toPromise();
    if (result.error)
      span.setAttr(
        'passwords.error_code',
        errorCode(result.error) ?? 'network'
      );
  });
}

/**
 * Read one item's metadata from the server into the cache, after a REST write
 * (which answers outside the cache) or a reveal moved it. A new item is not in
 * a cached list until that list is read again.
 */
export async function readVaultItem(
  client: Client,
  vaultId: string,
  itemId: string
): Promise<boolean> {
  return Telemetry.span('passwords.item.read', async (span) => {
    span.setAttr('passwords.vault_id', vaultId);
    span.setAttr('passwords.item_id', itemId);
    const result = await client
      .query(
        PasswordVaultItemMetadataDocument,
        { vaultId, itemId },
        { requestPolicy: 'network-only' }
      )
      .toPromise();
    if (result.error)
      span.setAttr(
        'passwords.error_code',
        errorCode(result.error) ?? 'network'
      );
    return !result.error;
  });
}

/**
 * A durable write's outcome: committed (with the server's answer), held in
 * the offline queue, or refused.
 */
function writeResult<TData, Variables extends AnyVariables>(
  result: OperationResult<TData, Variables>
):
  | { kind: 'committed'; data: TData | undefined }
  | { kind: 'queued' }
  | { kind: 'failed'; error: CombinedError } {
  const disposition = optimisticMutationDispositionOf(result);
  if (disposition?.kind === 'queued') return { kind: 'queued' };
  if (disposition?.kind === 'permanently-failed')
    return { kind: 'failed', error: disposition.error };
  if (result.error) return { kind: 'failed', error: result.error };
  return { kind: 'committed', data: result.data };
}

/**
 * The vault's metadata over the normalized GraphQL cache: the list read,
 * metadata-only writes with optimistic answers, and the vault's live updates.
 * A team's vault id is its team's id. Ends with its Solid owner.
 */
export function createGraphqlVaultMetadata(
  client: Client,
  vaultId: string,
  /**
   * Whether a normalized cache keeps this client's reads current. Without one
   * (the cache rolled out off, or failed), a write's answer reaches no list,
   * so the list is read again after each write instead.
   */
  liveCache: () => boolean
): PasswordVaultMetadata {
  const list = createVaultListQuery(client, vaultId);
  const vaultOf = (data: PasswordVaultMetadataQuery): VaultData | undefined =>
    data.user.passwordVault ?? undefined;

  // Rows keep their objects while their metadata is unchanged, so rows keyed
  // by identity stay mounted as the list updates. Compared by value, keyed by
  // id: without the cache the result is a reconciled store whose row objects
  // stay the same while their fields change.
  let shownItems = new Map<string, PasswordItem>();
  const items = createMemo((): VaultRead<PasswordItem[]> => {
    const data = list.data;
    if (data === undefined)
      return list.isPending ? { t: 'loading' } : { t: 'failed' };
    const vault = vaultOf(querySnapshot(data));
    if (!vault) return { t: 'failed' };
    // An item filed in a folder the list no longer holds is unfiled, as the
    // server leaves it once a folder delete commits: a delete still queued
    // offline removes the folder before the server unfiles its items.
    const folderIds = new Set(vault.folders.map((folder) => folder.id));
    const next = new Map<string, PasswordItem>();
    const value = vault.items.items.flatMap((item) => {
      const mapped = passwordItemFromGraphql(item);
      if (!mapped) return [];
      const filed =
        mapped.folderId === null || folderIds.has(mapped.folderId)
          ? mapped
          : { ...mapped, folderId: null };
      const previous = shownItems.get(filed.id);
      const shown = previous && deepEqual(previous, filed) ? previous : filed;
      next.set(shown.id, shown);
      return [shown];
    });
    shownItems = next;
    return { t: 'ready', value };
  });
  let shownFolders = new Map<string, PasswordFolder>();
  const folders = createMemo((): VaultRead<PasswordFolder[]> => {
    const data = list.data;
    if (data === undefined)
      return list.isPending ? { t: 'loading' } : { t: 'failed' };
    const vault = vaultOf(querySnapshot(data));
    if (!vault) return { t: 'failed' };
    const next = new Map<string, PasswordFolder>();
    const value = vault.folders.map((folder) => {
      const mapped = passwordFolder(folder);
      const previous = shownFolders.get(mapped.id);
      const shown = previous && deepEqual(previous, mapped) ? previous : mapped;
      next.set(shown.id, shown);
      return shown;
    });
    shownFolders = next;
    return { t: 'ready', value };
  });

  const listSelection = () =>
    select(PasswordVaultMetadataDocument, {
      vaultId,
      limit: VAULT_ITEMS_LIMIT,
    })
      .field('user')
      .field('passwordVault');
  // A link patch on a list the cache does not hold yet would fail the whole
  // write; before the first answer, the answer brings the list.
  const listUpdates = (
    patches: () => OptimisticUpdate[]
  ): OptimisticUpdate[] => (items().t === 'ready' ? patches() : []);

  let refreshing: Promise<void> | undefined;
  let refreshAgain = false;
  let stopped = false;
  /** One list read at a time; a request during one reads once more after it. */
  function refresh(): Promise<void> {
    if (refreshing) {
      refreshAgain = true;
      return refreshing;
    }
    refreshing = Telemetry.span('passwords.vault.read', async (span) => {
      span.setAttr('passwords.vault_id', vaultId);
      let reads = 0;
      try {
        do {
          refreshAgain = false;
          reads++;
          const result = await list.refetch({ requestPolicy: 'network-only' });
          if (result.error)
            span.setAttr(
              'passwords.error_code',
              errorCode(result.error) ?? 'network'
            );
        } while (refreshAgain && !stopped);
      } finally {
        span.setAttr('passwords.vault.reads', reads);
        refreshing = undefined;
      }
    });
    return refreshing;
  }

  /**
   * Run one durable write under its span. A change the server saved but could
   * not read back is saved: its prediction is dropped with the failed answer,
   * so the list is read again for what the server holds.
   */
  async function write<TData, Variables extends AnyVariables>(
    name: string,
    ids: Record<string, string>,
    send: () => Promise<OperationResult<TData, Variables>>
  ): PasswordResult<TData | undefined> {
    return Telemetry.span(name, async (span) => {
      span.setAttr('passwords.vault_id', vaultId);
      for (const [key, id] of Object.entries(ids)) span.setAttr(key, id);
      const outcome = writeResult(await send());
      if (outcome.kind !== 'failed') {
        span.setAttr('passwords.outcome', outcome.kind);
        if (outcome.kind === 'committed' && !liveCache()) await refresh();
        return ok(outcome.kind === 'committed' ? outcome.data : undefined);
      }
      const code = errorCode(outcome.error);
      span.setAttr('passwords.error_code', code ?? 'network');
      if (code === 'READ_AFTER_WRITE_FAILED') {
        await refresh();
        return ok(undefined);
      }
      span.error(`${name} failed`);
      return err(passwordFailureFromGraphql(outcome.error));
    });
  }

  const metadata: PasswordVaultMetadata = {
    items,
    folders,
    connectionProblem: () =>
      list.error ? connectionProblemFromGraphql(list.error) : undefined,
    loading: () => list.isLoading,
    refresh,
    // After a REST write: read the one item into the cache. When that read
    // fails, or no cache holds the list, read the list, whose failure shows as
    // the vault's connection problem with its Retry.
    async refreshItem(itemId) {
      if (liveCache() && (await readVaultItem(client, vaultId, itemId))) return;
      await refresh();
    },
    async setFavorite(id, favorite) {
      const optimistic: OptimisticResponse<SetPasswordItemFavoriteMutation> = {
        setPasswordItemFavorite: { __typename: ITEM_TYPENAME, id, favorite },
      };
      const result = await write(
        'passwords.favorite',
        { 'passwords.item_id': id },
        () =>
          executeOptimisticMutation(
            client,
            SetPasswordItemFavoriteDocument,
            { vaultId, itemId: id, favorite },
            optimistic,
            {
              // A newer star of the same item replaces an older queued one.
              uuid: uuidv5(
                JSON.stringify(['setPasswordItemFavorite', vaultId, id]),
                FAVORITE_UUID_NAMESPACE
              ),
            }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async move(item, folderId) {
      const optimistic: OptimisticResponse<MovePasswordItemMutation> = {
        movePasswordItem: { __typename: ITEM_TYPENAME, id: item.id, folderId },
      };
      const result = await write(
        'passwords.move',
        { 'passwords.item_id': item.id },
        () =>
          executeOptimisticMutation(
            client,
            MovePasswordItemDocument,
            {
              vaultId,
              itemId: item.id,
              folderId,
              expectedVersion: item.version,
            },
            optimistic,
            { uuid: uuidv7() }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async share(id, grants) {
      const optimistic: OptimisticResponse<SharePasswordItemMutation> = {
        sharePasswordItem: {
          __typename: ITEM_TYPENAME,
          id,
          shared: grants.length > 0,
          shareCount: grants.length,
          sharedWithTeam: grants.some((grant) => grant.kind === 'team'),
        },
      };
      const result = await write(
        'passwords.share',
        { 'passwords.item_id': id },
        () =>
          executeOptimisticMutation(
            client,
            SharePasswordItemDocument,
            { vaultId, itemId: id, grants: grants.map(grantInput) },
            optimistic,
            { uuid: uuidv7() }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async remove(id) {
      const optimistic: OptimisticResponse<DeletePasswordItemMutation> = {
        deletePasswordItem: {
          __typename: 'GraphqlCacheDeletion',
          graphqlTypeName: ITEM_TYPENAME,
          entityId: id,
        },
      };
      const result = await write(
        'passwords.delete',
        { 'passwords.item_id': id },
        () =>
          executeOptimisticMutation(
            client,
            DeletePasswordItemDocument,
            { vaultId, itemId: id },
            optimistic,
            {
              uuid: uuidv7(),
              updates: listUpdates(() => [
                update(
                  listSelection().field('items').field('items'),
                  remove({ __typename: ITEM_TYPENAME, id })
                ),
              ]),
            }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async clearCredentialUse(id) {
      const optimistic: OptimisticResponse<ClearPasswordItemCredentialUseMutation> =
        {
          clearPasswordItemCredentialUse: {
            __typename: ITEM_TYPENAME,
            id,
            credentialUse: null,
          },
        };
      const result = await write(
        'passwords.credential_use.clear',
        { 'passwords.item_id': id },
        () =>
          executeOptimisticMutation(
            client,
            ClearPasswordItemCredentialUseDocument,
            { vaultId, itemId: id },
            optimistic,
            { uuid: uuidv7() }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async createFolder(name, parentId) {
      // The id is minted here and sent, so a replay creates the folder once.
      const id = uuidv7();
      const optimistic: OptimisticResponse<CreatePasswordFolderMutation> = {
        createPasswordFolder: {
          __typename: FOLDER_TYPENAME,
          id,
          vaultId,
          name,
          parentId,
        },
      };
      const result = await write(
        'passwords.folder.create',
        { 'passwords.folder_id': id },
        () =>
          executeOptimisticMutation(
            client,
            CreatePasswordFolderDocument,
            { vaultId, id, name, parentId },
            optimistic,
            {
              uuid: id,
              updates: listUpdates(() => [
                update(
                  listSelection().field('folders'),
                  prependUnique({ __typename: FOLDER_TYPENAME, id })
                ),
              ]),
            }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async renameFolder(id, name) {
      const optimistic: OptimisticResponse<RenamePasswordFolderMutation> = {
        renamePasswordFolder: { __typename: FOLDER_TYPENAME, id, name },
      };
      const result = await write(
        'passwords.folder.rename',
        { 'passwords.folder_id': id },
        () =>
          executeOptimisticMutation(
            client,
            RenamePasswordFolderDocument,
            { vaultId, folderId: id, name },
            optimistic,
            { uuid: uuidv7() }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async moveFolder(id, parentId) {
      const optimistic: OptimisticResponse<MovePasswordFolderMutation> = {
        movePasswordFolder: { __typename: FOLDER_TYPENAME, id, parentId },
      };
      const result = await write(
        'passwords.folder.move',
        { 'passwords.folder_id': id },
        () =>
          executeOptimisticMutation(
            client,
            MovePasswordFolderDocument,
            { vaultId, folderId: id, parentId },
            optimistic,
            { uuid: uuidv7() }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
    async deleteFolder(id) {
      const current = folders();
      const removed = [
        ...folderSubtree(current.t === 'ready' ? current.value : [], id),
      ];
      const optimistic: OptimisticResponse<DeletePasswordFolderMutation> = {
        deletePasswordFolder: {
          folders: removed.map((folderId) => ({
            __typename: 'GraphqlCacheDeletion',
            graphqlTypeName: FOLDER_TYPENAME,
            entityId: folderId,
          })),
          unfiledItemIds: [],
        },
      };
      const result = await write(
        'passwords.folder.delete',
        { 'passwords.folder_id': id },
        () =>
          executeOptimisticMutation(
            client,
            DeletePasswordFolderDocument,
            { vaultId, folderId: id },
            optimistic,
            {
              uuid: uuidv7(),
              // The answer names the items it unfiled by id only: read the
              // list again for where they are now, whenever the delete
              // commits, a queued one too.
              revalidations: [
                {
                  document: PasswordVaultMetadataDocument,
                  variables: { vaultId, limit: VAULT_ITEMS_LIMIT },
                },
              ],
              updates: listUpdates(() =>
                removed.map((folderId) =>
                  update(
                    listSelection().field('folders'),
                    remove({ __typename: FOLDER_TYPENAME, id: folderId })
                  )
                )
              ),
            }
          ).toPromise()
      );
      return result.map(() => undefined);
    },
  };

  // Ids the cached list holds, kinds this client does not show included, so
  // a change to one of those never reads the whole list again.
  const known = () => {
    const vault = list.data ? vaultOf(querySnapshot(list.data)) : undefined;
    return {
      items: new Set(vault?.items.items.map((item) => item.id) ?? []),
      folders: new Set(vault?.folders.map((folder) => folder.id) ?? []),
    };
  };
  const stopFollowing = followVaultUpdates(client, vaultId, (updates) => {
    // Empty: the stream listens (again), so changes before it are read now.
    if (updates.length === 0 || needsListRead(updates, known()))
      fireAndForget(refresh(), 'passwords');
  });
  onCleanup(() => {
    stopped = true;
    stopFollowing();
  });
  return metadata;
}

/**
 * Follow the vault's changes. Every payload reaches `onUpdates`, the first
 * (empty) one of each stream too. A stream that ends or fails is reopened
 * after a backoff, and its first payload says to read the vault again: the
 * changes it missed are not replayed.
 */
function followVaultUpdates(
  client: Client,
  vaultId: string,
  onUpdates: (updates: readonly VaultUpdate[]) => void
): () => void {
  let stopped = false;
  let failures = 0;
  let unsubscribe: (() => void) | undefined;
  let reopen: ReturnType<typeof setTimeout> | undefined;

  const open = () => {
    let ended = false;
    let listeningSince: number | undefined;
    const end = (reason: 'error' | 'ended') => {
      if (ended || stopped) return;
      ended = true;
      // A stream that listened for a while was healthy: start the backoff over.
      if (
        listeningSince !== undefined &&
        Date.now() - listeningSince >= HEALTHY_STREAM_MS
      )
        failures = 0;
      const delay =
        RESUBSCRIBE_DELAYS_MS[
          Math.min(failures, RESUBSCRIBE_DELAYS_MS.length - 1)
        ];
      failures += 1;
      Telemetry.warn('passwords.vault.updates_interrupted', {
        'passwords.vault_id': vaultId,
        'passwords.updates.reason': reason,
        'passwords.updates.failures': failures,
        'passwords.updates.delay_ms': delay,
      });
      // Reopened from a timer, never inside the ending source's own callback.
      reopen = setTimeout(() => {
        reopen = undefined;
        unsubscribe?.();
        if (stopped) return;
        open();
      }, delay);
    };
    ({ unsubscribe } = pipe(
      client.subscription(PasswordVaultUpdatesDocument, { vaultId }),
      onEnd(() => end('ended')),
      subscribe((result) => {
        if (ended) return;
        if (result.error) {
          end('error');
          return;
        }
        const updates = result.data?.passwordVaultUpdates;
        if (!updates) return;
        listeningSince ??= Date.now();
        onUpdates(updates);
      })
    ));
  };
  open();

  return () => {
    stopped = true;
    clearTimeout(reopen);
    unsubscribe?.();
  };
}
