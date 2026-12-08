import { t } from '@app/lib/i18n';
import { confirmDialog } from '@ui/components/ConfirmDialog';
import { type Owner, Show } from 'solid-js';

/** What the confirmation for a project's new agent names. */
export type ProjectAgentConfirmation = {
  agentName: string;
  projectName: string;
  /** The live tasks already in the project; unknown when the read failed. */
  taskCount: number | undefined;
};

/**
 * Asks before a project with tasks gets an agent, which then works on every
 * task created in or moved into it with the person's AI allowance: a modal on
 * desktop, a full-width sheet on phones. Resolves with the choice.
 */
export async function confirmProjectAgent(
  confirmation: ProjectAgentConfirmation,
  owner?: Owner | null
): Promise<boolean> {
  const project = confirmation.projectName || t('agentAssignee.thisProject');
  const agent = confirmation.agentName;
  return confirmDialog(
    {
      title: t('agentAssignee.confirmTitle', { agent, project }),
      body: (
        <p>
          {t('agentAssignee.confirmBody', { agent, project })}{' '}
          {t('agentAssignee.confirmScope')}
          <Show when={confirmation.taskCount}>
            {(count) => (
              <> {t('agentAssignee.confirmExisting', { count: count() })}</>
            )}
          </Show>
        </p>
      ),
      confirmLabel: t('agentAssignee.confirmAdd'),
      cancelLabel: t('common.cancel'),
    },
    { owner }
  );
}
