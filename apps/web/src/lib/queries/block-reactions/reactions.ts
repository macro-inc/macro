import { useUserContext } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import type { Telemetry } from '@macro-inc/observability';
import {
  assertQueryAccount,
  captureQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import { useEntitySubscription } from '@service-connection/client';
import { documentBlockReactionsClient } from '@service-storage/block-reactions';
import type { DocumentBlockReactions } from '@service-storage/generated/schemas/documentBlockReactions';
import {
  queryOptions,
  useMutation,
  useMutationState,
  useQuery,
} from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';
import { queryClient } from '../client';
import { blockReactionKeys } from './keys';
import { invalidateBlockReactions } from './sync';

type BlockReactionEdit = (
  | { kind: 'reaction'; blockId: string; emoji: string; add: boolean }
  | { kind: 'clear'; blockId: string }
) & { traceContext?: ReturnType<typeof Telemetry.captureContext> };

type PendingEdit = {
  edit: BlockReactionEdit;
  documentId: string;
  account: QueryAccount;
};

const EMPTY_REACTIONS: DocumentBlockReactions[] = [];

function useBlockReactionAccount() {
  const { isAuthenticated, userId } = useUserContext();
  return () => captureQueryAccount(isAuthenticated() ? userId() : undefined);
}

function documentReactionsOptions(documentId: string, account?: QueryAccount) {
  return queryOptions({
    ...blockReactionKeys.document(documentId),
    enabled: !!account,
    queryFn: async ({ signal }) => {
      assertQueryAccount(account);
      const data = await documentBlockReactionsClient.list(documentId, signal);
      assertQueryAccount(account);
      return data;
    },
  });
}

function applyEdit(
  blocks: DocumentBlockReactions[],
  { edit, account }: PendingEdit
): DocumentBlockReactions[] {
  const block = blocks.find((block) => block.block_id === edit.blockId);
  if (edit.kind === 'clear') {
    return blocks.filter((block) => block.block_id !== edit.blockId);
  }

  const reactions = block?.reactions ?? [];
  const existing = reactions.find((reaction) => reaction.emoji === edit.emoji);
  const users = existing?.users ?? [];
  if (users.includes(account.userId) === edit.add) return blocks;
  const nextUsers = edit.add
    ? [...users, account.userId]
    : users.filter((user) => user !== account.userId);
  const reaction = {
    emoji: edit.emoji,
    users: nextUsers,
    count: nextUsers.length,
  };
  const nextReactions = existing
    ? reactions.map((item) => (item === existing ? reaction : item))
    : [...reactions, reaction];
  const nextBlock = {
    block_id: edit.blockId,
    reactions: nextReactions.filter((item) => item.count > 0),
  };

  return block
    ? blocks
        .map((item) => (item === block ? nextBlock : item))
        .filter((item) => item.reactions.length > 0)
    : [...blocks, nextBlock];
}

function refreshSubscription(entity: { entity_id: string }) {
  fireAndForget(
    invalidateBlockReactions(entity.entity_id),
    'block-reactions-subscription'
  );
}

/** Read grouped reactions, subscribe to document updates, and include pending edits. */
export function useDocumentBlockReactions(documentId: Accessor<string>) {
  const account = useBlockReactionAccount();
  useEntitySubscription(
    () =>
      account() && {
        entity_id: documentId(),
        entity_type: 'document',
      },
    refreshSubscription
  );
  const query = useQuery(() =>
    documentReactionsOptions(documentId(), account())
  );
  const pending = useMutationState(() => ({
    filters: { mutationKey: blockReactionKeys.edit._def, status: 'pending' },
    select: (mutation) => mutation.state.context as PendingEdit | undefined,
  }));
  // Rebase pending edits over every server snapshot. An error removes only
  // its own edit, so rollback cannot undo a different user's update.
  const reactions = createMemo(() => {
    if (!account()) return EMPTY_REACTIONS;
    // Reading a pending query's data would suspend the nearest Suspense.
    let blocks = query.isSuccess ? query.data : EMPTY_REACTIONS;
    for (const edit of pending()) {
      if (
        edit?.documentId === documentId() &&
        isCurrentQueryAccount(edit.account)
      ) {
        blocks = applyEdit(blocks, edit);
      }
    }
    return blocks;
  });
  return { query, reactions };
}

/** Queue edits in order. Pass an interaction context captured before calling mutate to trace queued requests. */
export function useDocumentBlockReactionMutation(documentId: Accessor<string>) {
  const currentAccount = useBlockReactionAccount();
  return useMutation(() => {
    const id = documentId();
    const queryKey = blockReactionKeys.document(id).queryKey;
    return {
      mutationKey: blockReactionKeys.edit(id).queryKey,
      scope: { id: `document-block-reactions:${id}` },
      meta: { queryAccount: currentAccount() },
      onMutate: async (
        edit: BlockReactionEdit,
        context
      ): Promise<PendingEdit> => {
        const account = mutationQueryAccount(context);
        assertQueryAccount(account);
        await queryClient.cancelQueries({ queryKey, exact: true });
        assertQueryAccount(account);
        return { edit, documentId: id, account };
      },
      mutationFn: (edit: BlockReactionEdit, context) => {
        const account = mutationQueryAccount(context);
        assertQueryAccount(account);
        const send = () =>
          edit.kind === 'clear'
            ? documentBlockReactionsClient.clear(id, edit.blockId)
            : documentBlockReactionsClient.react(id, edit.blockId, {
                emoji: edit.emoji,
                add: edit.add,
              });
        return edit.traceContext ? edit.traceContext.run(send) : send();
      },
      onSettled: async (_data, _error, _edit, pendingEdit) => {
        if (!pendingEdit || !isCurrentQueryAccount(pendingEdit.account)) return;
        await invalidateBlockReactions(id);
      },
    };
  });
}
