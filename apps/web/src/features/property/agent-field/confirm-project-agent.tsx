import { t } from '@app/lib/i18n';
import { confirmDialog } from '@ui/components/ConfirmDialog';
import type { Owner } from 'solid-js';
import { Show } from 'solid-js';

/** What the confirmation for a project agent says. */
export type ProjectAgentConfirmation = {
  agentName: string;
  projectName: string;
  /** Tasks already in the project, which keep their own agent (or none). */
  taskCount: number | undefined;
};

/**
 * Asks before a project gets an agent, which then works on every task created
 * in or moved into it and spends the person's AI allowance: a modal on
 * desktop, a full-width sheet on phones. Resolves with the choice.
 */
export async function confirmProjectAgent(
  confirmation: ProjectAgentConfirmation,
  owner?: Owner | null
): Promise<boolean> {
  const project = confirmation.projectName || t('agentField.thisProject');
  return confirmDialog(
    {
      title: t('agentField.confirmTitle', {
        agent: confirmation.agentName,
        project,
      }),
      body: (
        <>
          <p>
            {t('agentField.confirmBody', {
              agent: confirmation.agentName,
              project,
            })}
          </p>
          <Show when={confirmation.taskCount}>
            {(count) => (
              <p class="mt-2">
                {t('agentField.confirmExisting', { count: count() })}
              </p>
            )}
          </Show>
        </>
      ),
      confirmLabel: t('agentField.confirmAdd'),
      cancelLabel: t('common.cancel'),
    },
    { owner }
  );
}
