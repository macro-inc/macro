import { beginInteraction } from '@app/observability/flow';
import { throwOnErr } from '@core/util/result';
import {
  optimisticMutationContext,
  optimisticMutationDispositionOf,
} from '@graphql-cache/exchange/optimistic';
import { Telemetry } from '@macro-inc/observability';
import { emailClient } from '@service-email/client';
import {
  EmailThreadLabelsDocument,
  UpdateEmailThreadLabelDocument,
} from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import { useMutation } from '@tanstack/solid-query';
import {
  assertQueryAccount,
  isCurrentQueryAccount,
  mutationQueryAccount,
} from '../auth/account-scope';
import { useQueryAccount } from '../auth/use-query-account';
import { queryClient } from '../client';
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

/** Label writes carry the inbox explicitly, including for secondary inboxes. */
export function useEmailLabelMutation() {
  const account = useQueryAccount();
  return useMutation(() => ({
    meta: { queryAccount: account() },
    mutationFn: async (
      change: LabelChange,
      context
    ): Promise<'saved' | 'pending'> => {
      assertQueryAccount(mutationQueryAccount(context));
      const interaction = beginInteraction(`email.labels.${change.kind}`);
      return interaction.span
        .run(() =>
          Telemetry.span('email.labels.write', async (span) => {
            span.setAttr('email.link.id', change.linkId);
            if (change.kind === 'create') {
              await throwOnErr(() =>
                emailClient.createLabel(change.linkId, {
                  label_name: change.name,
                })
              );
              return 'saved';
            }
            span.setAttr('email.label.id', change.labelId);
            if (change.kind === 'rename') {
              const result = await throwOnErr(() =>
                emailClient.renameLabel(change.linkId, change.labelId, {
                  label_name: change.name,
                })
              );
              return result.synchronized ? 'saved' : 'pending';
            }
            if (change.kind === 'delete') {
              await throwOnErr(() =>
                emailClient.deleteLabel(change.linkId, change.labelId)
              );
              return 'saved';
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
                  {},
                  {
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
            if (disposition?.kind === 'queued') return 'pending';
            if (disposition?.kind === 'permanently-failed')
              throw disposition.error;
            if (result.error) throw result.error;
            if (!result.data?.updateEmailThreadLabel)
              throw new Error('Label update returned no thread');
            return 'saved';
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
