import type { ShareItemType } from '@core/component/TopBar/linkShare';
import type { ResultError } from '@core/util/result';
import { throwOnErr } from '@core/util/result';
import type { Span } from '@macro-inc/observability';
import { accessRequestKeys } from '@queries/access-requests/keys';
import { accessRequestsClient } from '@queries/access-requests/requests';
import { updateAgentSessionSharePermissions } from '@queries/agent-session/share-permissions';
import { setCallRecordTeamShareCache } from '@queries/call/call';
import { queryClient } from '@queries/client';
import { queryReadyGate } from '@queries/gate';
import {
  shareChannelNamesQueryOptions,
  sharePermissionsQueryOptions,
} from '@queries/share/share-permissions';
import { updateDatabaseSharePermissions } from '@queries/storage/databases';
import { updateEntitySharePolicy } from '@queries/storage/entity-mutations';
import { updateFormSharePermissions } from '@queries/storage/forms';
import type { ShareEntity } from '@service-storage/generated/schemas/shareEntity';
import type { UpdateSharePermissionRequestV2 } from '@service-storage/generated/schemas/updateSharePermissionRequestV2';
import { keepPreviousData, useQueries, useQuery } from '@tanstack/solid-query';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { type Accessor, createMemo } from 'solid-js';
import {
  type AccessChangeError,
  type AccessItem,
  accessControls,
  directRemovals,
  hasAccessControls,
  type ItemAccessChange,
  type ItemAccessState,
  linkOffRemovesPeople,
  readItemAccess,
  type SharePolicyRead,
  unplannedLinkSweeps,
} from '../core/bulk-access';
import {
  type ItemKey,
  itemKey,
  type ShareItemRef,
  type ShareKind,
} from '../core/share-item';
import { refused } from './channel-access';

const SHARE_ITEM_TYPES = {
  document: 'document',
  chat: 'chat',
  project: 'project',
  email: 'email',
  agent_session: 'agent_session',
  database: 'database',
  initiative: 'initiative',
  call: 'call',
  form: 'form',
  crm_pipeline: 'crm_pipeline',
  foreign: undefined,
} as const satisfies Record<ShareKind, ShareItemType | undefined>;

// Where people granted access directly, as by an approved request, are kept.
const DIRECT_ACCESS_ENTITIES = {
  document: 'document',
  chat: 'chat',
  project: 'project',
  email: 'email_thread',
  agent_session: 'agent_session',
  database: 'database',
  call: 'call',
  initiative: undefined,
  form: undefined,
  crm_pipeline: undefined,
  foreign: undefined,
} as const satisfies Record<ShareKind, ShareEntity['entityType'] | undefined>;

function directAccessEntity(item: ShareItemRef): ShareEntity | undefined {
  const entityType: ShareEntity['entityType'] | undefined =
    DIRECT_ACCESS_ENTITIES[item.kind];
  return entityType && { entityType, entityId: item.id };
}

/**
 * The people granted `target` directly; the access-requests rows read the same
 * cache. The card reads it again when it opens, since it acts on what it shows.
 */
function directAccessQueryOptions(target: ShareEntity) {
  return {
    queryKey: accessRequestKeys.entity(target.entityType, target.entityId)._ctx
      .grants.queryKey,
    queryFn: () => throwOnErr(() => accessRequestsClient.grants(target)),
    throwOnError: false,
    refetchOnMount: 'always' as const,
  };
}

function policyQueryOptions(item: ShareItemRef, type: ShareItemType) {
  return {
    ...sharePermissionsQueryOptions(item.id, type),
    throwOnError: false,
    refetchOnMount: 'always' as const,
  };
}

export type AccessTarget = ShareItemRef & {
  readonly name: string;
  /** Only an item's owner changes who has it. */
  readonly owned: boolean;
};

type PolicyRead = ShareItemRef & { readonly type: ShareItemType };
type GrantsRead = ShareItemRef & { readonly entity: ShareEntity };

/** Each target's current access, read from the caches its Share dialog reads. */
export function useItemAccess(
  targets: Accessor<readonly AccessTarget[]>,
  viewerId: Accessor<string | undefined>
): Accessor<readonly AccessItem[]> {
  const readable = createMemo(() =>
    targets().filter(({ owned, kind }) => owned && hasAccessControls(kind))
  );
  const policyReads = createMemo(() =>
    readable().flatMap((target): PolicyRead[] => {
      const type: ShareItemType | undefined = SHARE_ITEM_TYPES[target.kind];
      return type ? [{ kind: target.kind, id: target.id, type }] : [];
    })
  );
  const grantReads = createMemo(() =>
    readable().flatMap((target): GrantsRead[] => {
      const entity = accessControls(target.kind).people
        ? directAccessEntity(target)
        : undefined;
      return entity ? [{ kind: target.kind, id: target.id, entity }] : [];
    })
  );
  const policies = useQueries(() => ({
    queries: policyReads().map((read) => policyQueryOptions(read, read.type)),
  }));
  const grants = useQueries(() => ({
    queries: grantReads().map((read) => directAccessQueryOptions(read.entity)),
  }));

  return createMemo(() => {
    const policyAt = indexByKey(policyReads());
    const grantsAt = indexByKey(grantReads());
    const owner = viewerId() ?? '';
    return targets().map((target): AccessItem => {
      const key = itemKey(target);
      const policy = queryAt(policies, policyAt.get(key));
      const grant = queryAt(grants, grantsAt.get(key));
      const state = ((): ItemAccessState => {
        if (!hasAccessControls(target.kind)) return { t: 'unsupported' };
        if (!target.owned) return { t: 'not-owner' };
        if (!policy) return { t: 'failed' };
        if (policy.isPending || grant?.isPending) return { t: 'loading' };
        // The card acts on what it shows: access it couldn't read again may
        // have changed since, so the item is left out rather than acted on.
        if (
          !queryReadyGate(policy) ||
          policy.isRefetchError ||
          (grant && (!queryReadyGate(grant) || grant.isRefetchError))
        )
          return { t: 'failed' };
        const read: SharePolicyRead | null | undefined = policy.data;
        const granted = grant?.data;
        if (read === undefined || (grant && granted === undefined))
          return { t: 'failed' };
        return {
          t: 'loaded',
          access: readItemAccess(target.kind, read, granted, owner),
          // A read waiting for the network is not done either.
          refreshing:
            policy.isFetching ||
            policy.isPaused ||
            (grant !== undefined && (grant.isFetching || grant.isPaused)),
        };
      })();
      return { kind: target.kind, id: target.id, name: target.name, state };
    });
  });
}

function indexByKey(reads: readonly ShareItemRef[]): Map<ItemKey, number> {
  return new Map(reads.map((read, index) => [itemKey(read), index]));
}

function queryAt<Query>(
  queries: readonly Query[],
  index: number | undefined
): Query | undefined {
  return index === undefined ? undefined : queries[index];
}

// The database client returns neverthrow's ResultAsync, whose `then` does not
// satisfy TypeScript's PromiseLike. Both await to a Result.
type PolicyClient = (
  id: string,
  request: UpdateSharePermissionRequestV2
) =>
  | Promise<Result<unknown, readonly ResultError[]>>
  | ResultAsync<unknown, readonly ResultError[]>;

// The same writes the item's own Share dialog makes.
const POLICY_CLIENTS = {
  document: (id, request) => updateEntitySharePolicy('document', id, request),
  chat: (id, request) => updateEntitySharePolicy('chat', id, request),
  project: (id, request) => updateEntitySharePolicy('project', id, request),
  email: (id, request) => updateEntitySharePolicy('email', id, request),
  call: (id, request) => updateEntitySharePolicy('call', id, request),
  agent_session: (id, request) =>
    updateAgentSessionSharePermissions(id, request),
  database: (id, request) => updateDatabaseSharePermissions({ id, ...request }),
  form: (id, request) =>
    updateFormSharePermissions({
      id,
      channelSharePermissions: request.channelSharePermissions,
    }),
  initiative: undefined,
  crm_pipeline: undefined,
  foreign: undefined,
} satisfies Record<ShareKind, PolicyClient | undefined>;

// The database and form services refuse more channel changes in one request.
const MAX_CHANNEL_CHANGES_PER_REQUEST = 100;

/**
 * The requests for the channels, link and team parts of a change, none when
 * it has none: the first turns settings off, and channels go 100 at a time.
 */
function policyRequests(
  change: ItemAccessChange
): readonly UpdateSharePermissionRequestV2[] {
  const batches: (readonly string[])[] = [];
  for (
    let start = 0;
    start < change.channels.length;
    start += MAX_CHANNEL_CHANGES_PER_REQUEST
  )
    batches.push(
      change.channels.slice(start, start + MAX_CHANNEL_CHANGES_PER_REQUEST)
    );
  const [first = [], ...rest] = batches;
  const settings: UpdateSharePermissionRequestV2 = {
    // Null turns a setting off; leaving it out keeps it.
    ...(change.linkOff && { linkShare: null, linkShareAccessLevel: null }),
    ...(change.teamOff && { teamShareAccessLevel: null }),
  };
  const requests = [
    { ...settings, ...channelRemovals(first) },
    ...rest.map(channelRemovals),
  ];
  return requests.filter((request) => Object.keys(request).length > 0);
}

function channelRemovals(
  channelIds: readonly string[]
): UpdateSharePermissionRequestV2 {
  if (channelIds.length === 0) return {};
  return {
    channelSharePermissions: channelIds.map((channelId) => ({
      operation: 'remove' as const,
      channelId,
    })),
  };
}

type Write = () =>
  | Promise<Result<unknown, readonly ResultError[]>>
  | ResultAsync<unknown, readonly ResultError[]>;

const tryWrite = ResultAsync.fromThrowable(
  async (run: Write) => await run(),
  (thrown): AccessChangeError => {
    console.error('Failed to change access', thrown);
    return { kind: 'failed' };
  }
);

function write(run: Write): ResultAsync<void, AccessChangeError> {
  return tryWrite(run).andThen((result) =>
    result
      .map(() => undefined)
      .mapErr((errors): AccessChangeError => {
        console.error('Failed to change access', errors);
        return refused(errors) ? { kind: 'not-allowed' } : { kind: 'failed' };
      })
  );
}

const NOTHING_TO_WRITE = ok<void, AccessChangeError>(undefined);

const tryReadDirectAccess = ResultAsync.fromThrowable(
  async (entity: ShareEntity) => await accessRequestsClient.grants(entity),
  (thrown): AccessChangeError => {
    console.error('Failed to read direct access', thrown);
    return { kind: 'failed' };
  }
);

/**
 * Turning a document's link off removes everyone granted it directly, so
 * read them just before: anyone added since the card read them leaves the
 * item unchanged, and Try again asks first.
 */
async function checkLinkSweep(
  change: ItemAccessChange,
  entity: ShareEntity | undefined,
  span: Span
): Promise<Result<void, AccessChangeError>> {
  if (!change.linkOff || !linkOffRemovesPeople(change.item.kind))
    return NOTHING_TO_WRITE;
  if (!entity) return err({ kind: 'failed' });
  const read = await span.run(() =>
    tryReadDirectAccess(entity).andThen((result) =>
      result.mapErr((errors): AccessChangeError => {
        console.error('Failed to read direct access', errors);
        return refused(errors) ? { kind: 'not-allowed' } : { kind: 'failed' };
      })
    )
  );
  if (read.isErr()) return err(read.error);
  const added = unplannedLinkSweeps(change, read.value).length;
  span.setAttr('share.people_added', added);
  return added > 0 ? err({ kind: 'changed' }) : NOTHING_TO_WRITE;
}

/** Sends policy requests one after another, stopping at the first that fails. */
async function writePolicy(
  client: PolicyClient,
  id: string,
  requests: readonly UpdateSharePermissionRequestV2[],
  span: Span
): Promise<Result<void, AccessChangeError>> {
  for (const [index, request] of requests.entries()) {
    // The active span does not survive an `await`: enter it for each request.
    const result = await span.run(() => write(() => client(id, request)));
    if (result.isErr())
      return index > 0 ? err({ ...result.error, partly: true }) : result;
  }
  return NOTHING_TO_WRITE;
}

/**
 * Applies one item's change: its policy (one request, or one per 100
 * channels) and each person's grant in its own request, all under `span`.
 */
export async function applyItemAccessChange(
  change: ItemAccessChange,
  span: Span
): Promise<Result<void, AccessChangeError>> {
  const { item } = change;
  const requests = policyRequests(change);
  const client: PolicyClient | undefined = POLICY_CLIENTS[item.kind];
  const entity = directAccessEntity(item);
  if ((requests.length > 0 && !client) || (change.people.length > 0 && !entity))
    return err({ kind: 'failed' });
  const sweep = await checkLinkSweep(change, entity, span);
  if (sweep.isErr()) return sweep;

  const [policy, ...grants] = await Promise.all([
    client ? writePolicy(client, item.id, requests, span) : NOTHING_TO_WRITE,
    ...(entity
      ? directRemovals(change).map((userId) =>
          span.run(() =>
            write(() => accessRequestsClient.setGrant(entity, userId, null))
          )
        )
      : []),
  ]);
  // A call's own record shows its team access.
  if (change.teamOff && item.kind === 'call' && policy.isOk())
    setCallRecordTeamShareCache(item.id, false);
  const errors = [policy, ...grants].flatMap((result) =>
    result.isErr() ? [result.error] : []
  );
  if (errors.length === 0) return ok(undefined);
  const wrote =
    (requests.length > 0 && policy.isOk()) ||
    grants.some((grant) => grant.isOk());
  const kind = errors.some(({ kind }) => kind === 'not-allowed')
    ? 'not-allowed'
    : 'failed';
  return err(
    wrote || errors.some(({ partly }) => partly)
      ? { kind, partly: true }
      : { kind }
  );
}

/** The cached reads of the items' access. */
function itemAccessKeys(items: readonly ShareItemRef[]) {
  return items.flatMap((item) => {
    const type: ShareItemType | undefined = SHARE_ITEM_TYPES[item.kind];
    const entity = directAccessEntity(item);
    return [
      ...(type ? [sharePermissionsQueryOptions(item.id, type).queryKey] : []),
      // The grants and the access-request rows, as an approved request refreshes them.
      ...(entity
        ? [
            accessRequestKeys.entity(entity.entityType, entity.entityId)
              .queryKey,
          ]
        : []),
    ];
  });
}

/**
 * Cancels reads of the items' access already running: they may have started
 * before a change, and would put back what it replaced.
 */
export async function cancelItemAccessReads(items: readonly ShareItemRef[]) {
  await Promise.all(
    itemAccessKeys(items).map((queryKey) =>
      queryClient.cancelQueries({ queryKey })
    )
  );
}

/**
 * Reads the items' access again and settles once the reads do. Every read
 * starts before it returns, so a caller's active span covers them.
 */
export async function reloadItemAccess(items: readonly ShareItemRef[]) {
  await Promise.all(
    itemAccessKeys(items).map((queryKey) =>
      queryClient.invalidateQueries({ queryKey })
    )
  );
}

export type ChannelLabel = {
  readonly name: string;
  readonly direct: boolean;
};

export type ChannelLabels = {
  readonly labels: ReadonlyMap<string, ChannelLabel>;
  /** The names read are for the channels asked about, not the ones before. */
  readonly settled: boolean;
};

/** What each channel is called, from the read the Share dialog's roster makes. */
export function useChannelLabels(
  channelIds: Accessor<readonly string[]>
): Accessor<ChannelLabels> {
  const ids = createMemo(() => [...channelIds()].sort(), [], {
    equals: (a, b) => a.length === b.length && a.every((id, i) => id === b[i]),
  });
  // Removing a channel changes the ids; keep the names shown while the rest load.
  const names = useQuery(() => ({
    ...shareChannelNamesQueryOptions(ids()),
    placeholderData: keepPreviousData,
  }));
  return createMemo(() => {
    // Without names, a channel shows as a conversation, with no Remove.
    if (!queryReadyGate(names))
      return { labels: new Map(), settled: !names.isPending };
    const { previews } = names.data;
    return {
      labels: new Map(
        previews.flatMap((preview): [string, ChannelLabel][] =>
          preview.type === 'access'
            ? [
                [
                  preview.channel_id,
                  {
                    name: preview.channel_name,
                    direct: preview.channel_type === 'direct_message',
                  },
                ],
              ]
            : []
        )
      ),
      settled: !names.isPlaceholderData,
    };
  });
}
