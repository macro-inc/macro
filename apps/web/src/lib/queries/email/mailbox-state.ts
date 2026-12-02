import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { optimisticMutationDispositionOf } from '@graphql-cache/exchange/optimistic';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import {
  GroupSoupDocument,
  MailFolderSoupDocument,
  SetEmailThreadFolderStatesDocument,
  type SetEmailThreadFolderStatesInput,
  SoupDocument,
  SoupPreviewPageDocument,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { getActiveGraphqlSoupRevalidations } from '../soup/graphql/active-queries';
import { holdEmailTrash, releaseEmailTrashHolds } from './trash-visibility';

const FOLDER_BATCH_SIZE = 32;

const mailListDocuments = new Set([
  SoupDocument,
  SoupPreviewPageDocument,
  GroupSoupDocument,
  MailFolderSoupDocument,
]);

export async function setEmailMailboxFolderStates(
  threadIds: readonly string[],
  field: SetEmailThreadFolderStatesInput['field'],
  value: boolean
): Promise<PromiseSettledResult<void>[]> {
  // Undo and Restore show every thread again at once, not batch by batch.
  if (field === 'TRASHED' && !value) releaseEmailTrashHolds(threadIds);
  const context = Telemetry.captureContext();
  const client = getGraphqlSoupClient();
  const outcomes: PromiseSettledResult<void>[] = [];
  for (let start = 0; start < threadIds.length; start += FOLDER_BATCH_SIZE) {
    const batch = threadIds.slice(start, start + FOLDER_BATCH_SIZE);
    try {
      const settled = await context.run(() =>
        setEmailMailboxFolderState(
          client,
          { threadIds: batch, field, value },
          context
        )
      );
      outcomes.push(...settled);
    } catch (reason) {
      outcomes.push(
        ...batch.map(() => ({ status: 'rejected' as const, reason }))
      );
    }
  }
  return outcomes;
}

/** The returned thread updates local Mail membership. Server-owned lists,
 * including the list-keyed Spam and Trash pages, revalidate after replay too. */
async function setEmailMailboxFolderState(
  client: ReturnType<typeof getGraphqlSoupClient>,
  input: SetEmailThreadFolderStatesInput,
  trace: TraceContext
): Promise<PromiseSettledResult<void>[]> {
  const uuid =
    input.field === 'TRASHED' && input.value ? crypto.randomUUID() : undefined;
  const hold = uuid && holdEmailTrash(uuid, input.threadIds);
  let queued = false;
  let committed: SetEmailThreadFolderStatesInput['threadIds'] = [];
  try {
    const result = await client
      .mutation(
        SetEmailThreadFolderStatesDocument,
        { input },
        {
          [TRACE_PARENT_CONTEXT_KEY]: trace,
          optimisticMutation: {
            uuid,
            revalidations: getActiveGraphqlSoupRevalidations(client, {
              unmaintainedOnly: true,
            }).filter(({ document }) => mailListDocuments.has(document)),
          },
        }
      )
      .toPromise();
    const disposition = optimisticMutationDispositionOf(result);
    queued = disposition?.kind === 'queued';
    // Admission is the caller's receipt. Replay settles each thread independently.
    if (queued)
      return input.threadIds.map(() => ({
        status: 'fulfilled',
        value: undefined,
      }));
    if (disposition?.kind === 'permanently-failed') throw disposition.error;
    if (result.error) throw result.error;
    const acknowledged = new Map(
      result.data?.setEmailThreadFolderStates.map((thread) => [
        String(thread.threadId),
        thread,
      ])
    );
    committed = input.threadIds.filter((id) => {
      const thread = acknowledged.get(String(id));
      return thread && !thread.error;
    });
    return input.threadIds.map((id) => {
      const thread = acknowledged.get(String(id));
      if (!thread || thread.error)
        return {
          status: 'rejected',
          reason: new Error(
            thread?.error ?? 'Mailbox write was not acknowledged'
          ),
        };
      return { status: 'fulfilled', value: undefined };
    });
  } finally {
    // A queued Trash settles through the cache host's mutation settlement.
    if (!queued && hold) hold.settle(committed);
  }
}
