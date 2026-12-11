import { beginInteraction } from '@app/observability/flow';
import { catchToResult, throwOnErr } from '@core/util/result';
import { recordExternalWrite } from '@graphql-cache/exchange/external-writes';
import {
  optimisticMutationContext,
  optimisticMutationDispositionOf,
  prependUnique,
  remove,
  select,
  update,
} from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { emailClient } from '@service-email/client';
import {
  EmailThreadLabelsDocument,
  UpdateEmailThreadLabelDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { useMutation } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
} from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { queryClient } from '../client';
import { mapGraphqlThreadError } from './graphql/thread';
import { emailKeys } from './keys';
import { getEmailListRevalidations } from './list-revalidations';

type LabelChange =
  | { kind: 'create'; linkId: string; name: string }
  | { kind: 'delete'; linkId: string; labelId: string }
  | { kind: 'rename'; linkId: string; labelId: string; name: string }
  | {
      kind: 'assign';
      linkId: string;
      threadId: string;
      labelId: string;
      value: boolean;
    };

/** A created label's id, when the server returned one, for applying it next. */
export type LabelWriteResult = {
  status: 'saved' | 'pending';
  labelId?: string;
};
const SAVED: LabelWriteResult = { status: 'saved' };
const PENDING: LabelWriteResult = { status: 'pending' };

/** Label writes carry the inbox explicitly, including for secondary inboxes. */
export function useEmailLabelMutation() {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (
      change: LabelChange,
      context
    ): Promise<LabelWriteResult> => {
      assertQueryAccount(mutationQueryAccount(context));
      const interaction = beginInteraction(`email.labels.${change.kind}`);
      return interaction.span
        .run(() =>
          Telemetry.span('email.labels.write', async (span) => {
            span.setAttr('email.link.id', change.linkId);
            if (change.kind === 'create') {
              const created = await throwOnErr(() =>
                emailClient.createLabel(change.linkId, {
                  label_name: change.name,
                })
              );
              return { ...SAVED, labelId: created.label.id ?? undefined };
            }
            span.setAttr('email.label.id', change.labelId);
            if (change.kind === 'rename') {
              const result = await throwOnErr(() =>
                emailClient.renameLabel(change.linkId, change.labelId, {
                  label_name: change.name,
                })
              );
              return result.synchronized ? SAVED : PENDING;
            }
            if (change.kind === 'delete') {
              const generation = cacheSessionGeneration.capture();
              const cache = getGraphqlCacheHost();
              await throwOnErr(() =>
                emailClient.deleteLabel(change.linkId, change.labelId)
              );
              if (
                cache &&
                isCurrentQueryAccount(mutationQueryAccount(context)) &&
                cacheSessionGeneration.isCurrent(generation)
              ) {
                recordExternalWrite(cache, ['GraphqlSoupEmailLabel']);
                // The provider accepted deletion; a failed cache cleanup must not
                // turn that success into an invitation to repeat the write.
                await catchToResult(() =>
                  cache.deleteRecords(
                    [`GraphqlSoupEmailLabel:${change.labelId}`],
                    generation
                  )
                );
              }
              return SAVED;
            }
            span.setAttr('email.thread.id', change.threadId);
            const result = await getGraphqlSoupClient()
              .mutation(
                UpdateEmailThreadLabelDocument,
                {
                  input: {
                    threadId: change.threadId,
                    labelId: change.labelId,
                    value: change.value,
                  },
                },
                optimisticMutationContext(
                  {
                    updateEmailThreadLabel: {
                      __typename: 'GraphqlSoupEmailThread',
                      id: change.threadId,
                    },
                  },
                  {
                    updates: [
                      update(
                        select(EmailThreadLabelsDocument, {
                          threadId: change.threadId,
                        })
                          .field('user')
                          .field('emailThread')
                          .field('labels'),
                        (change.value ? prependUnique : remove)({
                          __typename: 'GraphqlSoupEmailLabel',
                          id: change.labelId,
                        })
                      ),
                    ],
                    revalidations: [
                      ...getEmailListRevalidations(),
                      {
                        document: EmailThreadLabelsDocument,
                        variables: { threadId: change.threadId },
                      },
                    ],
                  }
                )
              )
              .toPromise();
            const disposition = optimisticMutationDispositionOf(result);
            if (disposition?.kind === 'queued') return PENDING;
            await throwOnErr(async () => {
              const error =
                disposition?.kind === 'permanently-failed'
                  ? disposition.error
                  : result.error;
              if (error) return err(mapGraphqlThreadError(error).errors);
              if (!result.data?.updateEmailThreadLabel)
                return err([
                  {
                    code: 'MISSING_THREAD',
                    message: 'Label update returned no thread',
                  },
                ]);
              return ok(undefined);
            });
            return SAVED;
          })
        )
        .finally(interaction.end);
    },
    onSuccess: async (_data, change, _result, context) => {
      const owner = mutationQueryAccount(context);
      if (!isCurrentQueryAccount(owner) || change.kind === 'assign') return;
      // The write succeeded. Catalog refresh failures must not invite a second
      // creation or deletion; TanStack retains the data and exposes Retry.
      await queryClient.invalidateQueries({
        queryKey: emailKeys.userLabels(owner.userId).queryKey,
      });
      await queryClient.invalidateQueries({
        queryKey: emailKeys.settingsOperations(change.linkId).queryKey,
      });
    },
  }));
}
