import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Show } from 'solid-js';
import { match } from 'ts-pattern';
import { FailureNotice } from '../../settings/computers/components/failure-notice';
import type { AddRefusal } from '../../settings/core/team-agent-add';
import type { AddState } from '../core/add-state';

function refusalText(reason: AddRefusal): string {
  return match(reason)
    .with('invalid', () => t('teamAgents.invalid'))
    .with('not_enabled', () => t('teamAgents.notEnabled'))
    .with('on_trial', () => t('computers.trialBlocked'))
    .with('unavailable', () => t('teamAgents.computerUnavailable'))
    .with('in_progress', () => t('teamAgents.inviteInProgress'))
    .with('confirming', () => t('teamAgents.purchaseConfirming'))
    .with('has_computer', () => t('teamAgents.hasComputer'))
    .with('repository', () => t('teamAgents.repositoryFailed'))
    .with('unknown', () => t('teamAgents.failed'))
    .exhaustive();
}

/** What Add's state says on Confirm; nothing while editing or adding. */
function noticeText(state: AddState): string | undefined {
  return match(state)
    .with({ kind: 'editing' }, { kind: 'adding' }, () => undefined)
    .with({ kind: 'declined' }, () => t('agentCreator.declined'))
    .with({ kind: 'no_room' }, () => t('agentCreator.noRoom'))
    .with({ kind: 'no_computer' }, () => t('agentCreator.noComputer'))
    .with({ kind: 'added' }, ({ agent }) =>
      t('agentCreator.addedNotOpened', { name: agent.name })
    )
    .with({ kind: 'refused' }, ({ reason }) => refusalText(reason))
    .exhaustive();
}

/**
 * What Add answered on the Confirm step, when it didn't hand over to the
 * agent's DM: a declined card with Update card, or why it was refused.
 */
export function AddNotice(props: {
  state: AddState;
  onUpdateCard: () => void;
}) {
  return (
    <div data-add-agent-state={props.state.kind} class="empty:hidden">
      <Show when={noticeText(props.state)}>
        {(text) => (
          <FailureNotice
            actions={
              props.state.kind === 'declined' ? (
                <Button
                  type="button"
                  variant="secondary"
                  size="sm"
                  onClick={() => props.onUpdateCard()}
                >
                  {t('agentCreator.updateCard')}
                </Button>
              ) : undefined
            }
          >
            {text()}
          </FailureNotice>
        )}
      </Show>
    </div>
  );
}
