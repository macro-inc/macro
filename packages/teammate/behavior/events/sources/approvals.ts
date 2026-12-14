import { behavior } from '@macro-inc/muppet/core/behavior';
import { source } from '@macro-inc/muppet/core/event';
import type { ApprovalsContext } from '../../capabilities/approvals/context.ts';
import { maintenanceSource } from '../../context/runtime-maintenance.ts';

/**
 * Where the approvals area's live events come from: `approvalAnswers` emits
 * a hint when people answer an approval card. Reading it first opens the
 * stream, so a command that builds the behavior opens no socket.
 */
export const approvalsSources = (
  context: Pick<ApprovalsContext, 'approvals'>
) =>
  behavior().source({
    approvalAnswers: maintenanceSource(
      source(context.approvals.answers()),
      'dependent'
    ),
  });
