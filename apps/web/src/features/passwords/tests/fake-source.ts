import { fireAndForget } from '@core/util/fireAndForget';
import { err, ok } from 'neverthrow';
import { createSignal } from 'solid-js';
import type {
  ConnectionProblem,
  ImportBatchBody,
  ImportBatchResult,
  ImportRequestFailure,
  PasswordSource,
  PasswordVaultMetadata,
  VaultRead,
} from '../context/passwords-context';
import {
  folderSubtree,
  type PasswordFolder,
  type PasswordGrant,
  type PasswordItem,
  type PasswordValues,
} from '../core/types';

/** An item the fake starts with, such as one the viewer may only view. */
export type FakeSeed = { item: PasswordItem; values: PasswordValues };

/** Scripted import answers: busy rounds per source key, failed requests. */
export type FakeImportScript = {
  busy?: Map<string, number>;
  /**
   * Items whose verification code setup fails this many times: the item is
   * created and answered failed with its id, as the vault does. A later send
   * of the same item finishes the setup.
   */
  totpFailures?: Map<string, number>;
  /** Items answered `folder_missing` this many times, as if their folder were deleted mid-batch. */
  folderMissing?: Map<string, number>;
  failRequests?: number;
  /** Names of each duplicate-match request, in order. */
  matchRequests?: string[][];
  /** Duplicate-match requests fail, as when the vault cannot be reached. */
  failMatches?: boolean;
  /**
   * Requests whose items are created but whose answer is lost: the vault did
   * the work, the client sees a retryable failure.
   */
  loseResponses?: number;
  /** How the failed requests fail; retryable unless set. */
  failWith?: ImportRequestFailure;
  /** The team's vault was never set up: every item is answered `vault_not_provisioned`. */
  notProvisioned?: boolean;
  requests?: ImportBatchBody[];
};

/**
 * The in-memory vault: its REST calls, and its metadata as the cache would
 * show it. `list` and `folders` are what a read of the vault answers; a test
 * replaces them to delay or fail reads (rejecting with a `ConnectionProblem`
 * for a read that got no answer).
 */
export type FakePasswordSource = PasswordSource & {
  metadata: PasswordVaultMetadata;
  list(): Promise<PasswordItem[]>;
  folders(): Promise<PasswordFolder[]>;
};

export function createFakePasswordSource(
  seed: FakeSeed[] = [],
  script: FakeImportScript = {}
): FakePasswordSource {
  let items: PasswordItem[] = seed.map((entry) => entry.item);
  let folders: PasswordFolder[] = [];
  const values = new Map<string, PasswordValues>(
    seed.map((entry) => [entry.item.id, entry.values])
  );
  const grants = new Map<string, PasswordGrant[]>();
  const source: FakePasswordSource = {
    metadata: createFakeMetadata(),
    async list() {
      return items.map((item) => ({ ...item }));
    },
    async matchNames(names) {
      script.matchRequests?.push([...names]);
      if (script.failMatches) return err('failed');
      // As the vault does: lower(name) against names the client normalized.
      const wanted = new Set(names);
      return ok(items.filter((item) => wanted.has(item.name.toLowerCase())));
    },
    async folders() {
      return folders.map((folder) => ({ ...folder }));
    },
    async save(id, version, draft, operationId) {
      const timestamp = new Date().toISOString();
      const itemId = id ?? operationId;
      const currentGrants = grants.get(itemId) ?? [];
      const item: PasswordItem = {
        id: itemId,
        teamId: 'fixture-team',
        name: draft.name,
        kind: draft.kind,
        url: draft.url,
        folderId: draft.folderId,
        favorite: draft.favorite,
        shared: currentGrants.length > 0,
        shareCount: currentGrants.length,
        sharedWithTeam: id
          ? (items.find((item) => item.id === id)?.sharedWithTeam ?? true)
          : !draft.private,
        canManage: true,
        canEdit: true,
        // Saving keeps an agent's pin; only Clear removes it.
        credentialUse: id
          ? (items.find((item) => item.id === id)?.credentialUse ?? null)
          : null,
        version: (version ?? 0) + 1,
        hasTotp: false,
        createdAt: timestamp,
        updatedAt: timestamp,
        lastUsedAt: null,
      };
      items = [...items.filter((existing) => existing.id !== item.id), item];
      // Stored like the server's JSON: a copy, never the caller's live draft.
      values.set(item.id, JSON.parse(JSON.stringify(draft.values)));
      return ok(item);
    },
    async reveal(id, version) {
      const secret = values.get(id);
      if (!secret) return err('failed');
      return ok({ values: secret, version: version ?? 1 });
    },
    async username(id) {
      const secret = values.get(id);
      const item = items.find((item) => item.id === id);
      if (!secret || !item) return err('failed');
      return ok({ username: secret.username, version: item.version });
    },
    async copyUsername(id) {
      const secret = values.get(id);
      const item = items.find((item) => item.id === id);
      if (!secret || !item) return err('failed');
      return ok({ username: secret.username, version: item.version });
    },
    async copy(id) {
      const secret = values.get(id);
      if (!secret) return err('failed');
      return ok({ values: secret, version: 1 });
    },
    async history() {
      return ok([{ version: 1, createdAt: new Date().toISOString() }]);
    },
    async activity() {
      return ok([
        {
          id: 'fixture-create-event',
          action: 'create',
          occurredAt: '2026-11-06T21:00:00Z',
        },
      ]);
    },
    async grants(id) {
      return ok(grants.get(id) ?? []);
    },
    async setTotp(id) {
      items = items.map((item) =>
        item.id === id ? { ...item, hasTotp: true } : item
      );
      return ok(undefined);
    },
    async removeTotp() {
      return ok(undefined);
    },
    async totp() {
      return ok({
        code: '123456',
        validUntil: new Date(Date.now() + 30000).toISOString(),
        period: 30,
      });
    },
    async logo() {
      return err('failed');
    },
    async importBatch(importId, batch) {
      script.requests?.push(structuredClone(batch));
      if (script.failRequests && script.failRequests > 0) {
        script.failRequests--;
        return err(
          script.failWith ?? { retryable: true, reason: 'unreachable' }
        );
      }
      let targetFolderId: string | null = null;
      if (batch.target.kind === 'new') {
        const id = `${importId}:target`;
        if (!folders.some((folder) => folder.id === id))
          folders.push({ id, name: batch.target.name, parentId: null });
        targetFolderId = id;
      } else if (batch.target.kind === 'existing') {
        targetFolderId = batch.target.folderId;
      }
      const folderIds = new Map<string, string>();
      for (const source of batch.folders) {
        const id = `${importId}:${source.key}`;
        const parentId = source.parentKey
          ? (folderIds.get(source.parentKey) ?? null)
          : targetFolderId;
        if (!folders.some((folder) => folder.id === id))
          folders.push({ id, name: source.name, parentId });
        folderIds.set(source.key, id);
      }
      const answers: ImportBatchResult['items'] = batch.items.map((entry) => {
        if (script.notProvisioned)
          return {
            sourceKey: entry.sourceKey,
            outcome: 'failed',
            errorCode: 'vault_not_provisioned',
          };
        const busy = script.busy?.get(entry.sourceKey) ?? 0;
        if (busy > 0) {
          script.busy?.set(entry.sourceKey, busy - 1);
          return {
            sourceKey: entry.sourceKey,
            outcome: 'failed',
            errorCode: 'busy',
          };
        }
        const missing = script.folderMissing?.get(entry.sourceKey) ?? 0;
        if (missing > 0) {
          script.folderMissing?.set(entry.sourceKey, missing - 1);
          return {
            sourceKey: entry.sourceKey,
            outcome: 'failed',
            errorCode: 'folder_missing',
          };
        }
        const id = `${importId}:${entry.sourceKey}`;
        const totpFails = (script.totpFailures?.get(entry.sourceKey) ?? 0) > 0;
        if (totpFails)
          script.totpFailures?.set(
            entry.sourceKey,
            (script.totpFailures?.get(entry.sourceKey) ?? 1) - 1
          );
        const enrolled = entry.totp !== null && !totpFails;
        if (items.some((item) => item.id === id)) {
          if (totpFails)
            return {
              sourceKey: entry.sourceKey,
              outcome: 'failed',
              errorCode: 'vault_unavailable',
              itemId: id,
            };
          items = items.map((item) =>
            item.id === id && enrolled ? { ...item, hasTotp: true } : item
          );
          return {
            sourceKey: entry.sourceKey,
            outcome: 'already_present',
            itemId: id,
          };
        }
        const timestamp = new Date().toISOString();
        items = [
          ...items,
          {
            id,
            teamId: 'fixture-team',
            name: entry.name,
            kind: entry.kind,
            url: entry.url,
            folderId: entry.folderKey
              ? (folderIds.get(entry.folderKey) ?? null)
              : targetFolderId,
            favorite: entry.favorite,
            shared: false,
            shareCount: 0,
            sharedWithTeam: !batch.private,
            canManage: true,
            canEdit: true,
            credentialUse: null,
            version: 1,
            hasTotp: enrolled,
            createdAt: timestamp,
            updatedAt: timestamp,
            lastUsedAt: null,
          },
        ];
        values.set(id, structuredClone(entry.values));
        if (totpFails)
          return {
            sourceKey: entry.sourceKey,
            outcome: 'failed',
            errorCode: 'vault_unavailable',
            itemId: id,
          };
        return { sourceKey: entry.sourceKey, outcome: 'created', itemId: id };
      });
      if (script.loseResponses && script.loseResponses > 0) {
        script.loseResponses--;
        return err({ retryable: true, reason: 'unreachable' });
      }
      return ok({
        targetFolderId,
        folders: [...folderIds].map(([key, folderId]) => ({ key, folderId })),
        items: answers,
      });
    },
  };
  return source;

  /**
   * Metadata as the normalized cache shows it: what the last read answered,
   * with the vault's own metadata writes applied at once (they are optimistic
   * there). A REST write shows only once the vault reads the item or list
   * again, as in the app.
   */
  function createFakeMetadata(): PasswordVaultMetadata {
    const [revision, setRevision] = createSignal(0);
    const changed = () => setRevision((value) => value + 1);
    let shown: { items: PasswordItem[]; folders: PasswordFolder[] } | undefined;
    let failed = false;
    let problem: ConnectionProblem | undefined;
    let reading = 0;
    let started = false;

    async function refresh() {
      reading++;
      changed();
      try {
        const [listed, filed] = await Promise.all([
          source.list(),
          source.folders(),
        ]);
        shown = { items: listed, folders: filed };
        failed = false;
        problem = undefined;
      } catch (reason) {
        failed = shown === undefined;
        problem =
          reason === 'unreachable' || reason === 'serviceUnavailable'
            ? reason
            : undefined;
      } finally {
        reading--;
        changed();
      }
    }
    /** The first read of anything starts the vault's first load, as a mounted query does. */
    function tracked() {
      revision();
      if (started) return;
      started = true;
      queueMicrotask(() => {
        fireAndForget(refresh(), 'passwords-fixture');
      });
    }
    function read<T>(
      pick: (current: NonNullable<typeof shown>) => T
    ): VaultRead<T> {
      tracked();
      if (shown) return { t: 'ready', value: pick(shown) };
      return failed ? { t: 'failed' } : { t: 'loading' };
    }
    /** Write to the vault and to what shows, as an optimistic write does. */
    function apply(
      itemsChange: (current: PasswordItem[]) => PasswordItem[],
      foldersChange: (current: PasswordFolder[]) => PasswordFolder[] = (
        current
      ) => current
    ) {
      items = itemsChange(items);
      folders = foldersChange(folders);
      if (shown)
        shown = {
          items: itemsChange(shown.items),
          folders: foldersChange(shown.folders),
        };
      changed();
    }
    const patch =
      (id: string, change: Partial<PasswordItem>) =>
      (current: PasswordItem[]) =>
        current.map((item) => (item.id === id ? { ...item, ...change } : item));

    return {
      items: () => read((current) => current.items),
      folders: () => read((current) => current.folders),
      connectionProblem: () => {
        tracked();
        return problem;
      },
      loading: () => {
        tracked();
        return reading > 0;
      },
      refresh,
      async refreshItem(id) {
        const listed = await source.list();
        const found = listed.find((item) => item.id === id);
        if (!shown || !found) return;
        shown = {
          ...shown,
          items: shown.items.map((item) => (item.id === id ? found : item)),
        };
        changed();
      },
      async setFavorite(id, favorite) {
        if (!items.some((item) => item.id === id)) return err('failed');
        apply(patch(id, { favorite }));
        return ok(undefined);
      },
      async move(item, folderId) {
        apply(patch(item.id, { folderId }));
        return ok(undefined);
      },
      async share(id, next) {
        grants.set(id, next);
        apply(
          patch(id, {
            shared: next.length > 0,
            shareCount: next.length,
            sharedWithTeam: next.some((grant) => grant.kind === 'team'),
          })
        );
        return ok(undefined);
      },
      async remove(id) {
        values.delete(id);
        apply((current) => current.filter((item) => item.id !== id));
        return ok(undefined);
      },
      async clearCredentialUse(id) {
        const item = items.find((entry) => entry.id === id);
        if (!item) return err('failed');
        if (!item.canEdit) return err('forbidden');
        apply(patch(id, { credentialUse: null }));
        return ok(undefined);
      },
      async createFolder(name, parentId) {
        if (parentId && !folders.some((folder) => folder.id === parentId))
          return err('failed');
        const folder = { id: crypto.randomUUID(), name, parentId };
        apply(
          (current) => current,
          (current) => [...current, folder]
        );
        return ok(undefined);
      },
      async renameFolder(id, name) {
        if (!folders.some((folder) => folder.id === id)) return err('failed');
        apply(
          (current) => current,
          (current) =>
            current.map((folder) =>
              folder.id === id ? { ...folder, name } : folder
            )
        );
        return ok(undefined);
      },
      async moveFolder(id, parentId) {
        if (
          !folders.some((folder) => folder.id === id) ||
          (parentId && folderSubtree(folders, id).has(parentId))
        )
          return err('failed');
        apply(
          (current) => current,
          (current) =>
            current.map((folder) =>
              folder.id === id ? { ...folder, parentId } : folder
            )
        );
        return ok(undefined);
      },
      async deleteFolder(id) {
        if (!folders.some((folder) => folder.id === id)) return err('failed');
        const removed = folderSubtree(folders, id);
        apply(
          (current) =>
            current.map((item) =>
              item.folderId && removed.has(item.folderId)
                ? { ...item, folderId: null }
                : item
            ),
          (current) => current.filter((folder) => !removed.has(folder.id))
        );
        return ok(undefined);
      },
    };
  }
}

/** A vault's REST calls and metadata for a test that only mounts it. */
export function fakeVault(source = createFakePasswordSource()) {
  return { source, metadata: source.metadata };
}
