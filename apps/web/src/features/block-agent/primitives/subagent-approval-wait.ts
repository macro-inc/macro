import { t } from '@app/lib/i18n';
import { useOptionalAgentSession } from '../context/AgentSessionContext';

/**
 * What a subagent status line says while a call of the runs it covers
 * (`covers(runId)`) waits on a person, or `undefined` while none does. Only
 * the card above the parent's composer answers it; status lines just say it
 * waits.
 */
export function useSubagentApprovalWait(
  covers: (runId: string) => boolean
): () => string | undefined {
  const session = useOptionalAgentSession();
  return () => {
    const approvals = session?.toolApprovals;
    if (!approvals) return undefined;
    const held = approvals.pending().filter((request) => {
      const runId = request.subagent?.runId;
      return runId !== undefined && covers(runId);
    });
    if (held.length === 0) return undefined;
    return held.some((request) => approvals.canApprove(request))
      ? t('agentPermissionsChat.waitingForYourApproval')
      : t('agentPermissionsChat.waitingForApproval');
  };
}
