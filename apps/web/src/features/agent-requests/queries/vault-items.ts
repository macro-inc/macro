import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import {
  PasswordAgentPickerItemsDocument,
  type PasswordAgentPickerItemsQuery,
  PasswordVaultItemDocument,
} from '@service-storage/graphql/generated/graphql';
import type { Client } from '@urql/core';
import type { Accessor } from 'solid-js';
import {
  graphqlPasswordKind,
  passwordKindFromGraphql,
} from '../../passwords/graphql/kinds';
import type { Read } from '../context/agent-requests-context';
import {
  PICKER_LIMIT,
  type VaultPickerItem,
  type VaultPickerPage,
  type VaultPickerQuery,
} from '../core/request';

type PickerResult = PasswordAgentPickerItemsQuery['user']['passwordVault'];

/** The page's items, with any of a kind this client does not know left out. */
export function pickerPage(vault: NonNullable<PickerResult>): VaultPickerPage {
  const items = vault.items.items.flatMap((item): VaultPickerItem[] => {
    const kind = passwordKindFromGraphql(item.kind);
    if (!kind) return [];
    return [
      {
        id: item.id,
        name: item.name,
        kind,
        url: item.url,
        favorite: item.favorite,
        creatorId: item.creatorId,
        // Null when the agent directory could not answer: picking it may only
        // go to review, so it never reads as sharing now.
        canGrantToAgent: item.canGrantToAgent === true,
      },
    ];
  });
  return { items, more: vault.items.nextCursor !== null };
}

/**
 * A read of the viewer's vault through the normalized cache: cached data stays
 * on screen while the network answers or fails. A null vault (Passwords off,
 * or not the viewer's team) reads as failed.
 */
function readOf<Data, Value>(
  query: { isPending: boolean; data: Data | undefined },
  value: (data: Data) => Value | undefined
): Read<Value> {
  const data = query.data;
  if (data !== undefined) {
    const result = value(data);
    return result === undefined
      ? { t: 'failed' }
      : { t: 'ready', value: result };
  }
  return query.isPending ? { t: 'loading' } : { t: 'failed' };
}

/**
 * The first page of the vault's items of one kind for an agent's request,
 * read while `query` is defined.
 */
export function createPickerItemsQuery(
  client: Client,
  vaultId: string,
  query: Accessor<VaultPickerQuery | undefined>
): Accessor<Read<VaultPickerPage>> {
  const live = createLiveQuery(
    PasswordAgentPickerItemsDocument,
    () => {
      const current = query();
      if (!current) return undefined;
      return {
        vaultId,
        agentId: current.agentId,
        filter: {
          kinds: [graphqlPasswordKind(current.kind)],
          search: current.search || null,
        },
        limit: PICKER_LIMIT,
      };
    },
    () => ({
      client,
      requestPolicy: 'cache-and-network',
    })
  );
  return () =>
    readOf(live, (data) => {
      const vault = data.user.passwordVault;
      return vault ? pickerPage(vault) : undefined;
    });
}

/** An item's name, read while `itemId` is set; undefined until known. */
export function createItemNameQuery(
  client: Client,
  vaultId: string,
  itemId: Accessor<string | null>
): Accessor<string | undefined> {
  const live = createLiveQuery(
    PasswordVaultItemDocument,
    () => {
      const id = itemId();
      return id ? { vaultId, itemId: id } : undefined;
    },
    () => ({
      client,
      requestPolicy: 'cache-and-network',
    })
  );
  return () => live.data?.user.passwordVault?.item?.name;
}
