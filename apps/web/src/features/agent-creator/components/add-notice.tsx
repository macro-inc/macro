import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { Match, Switch } from 'solid-js';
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
    .with('repository', () => t('teamAgents.repositoryFailed'))
    .with('unknown', () => t('teamAgents.failed'))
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
      <Switch>
        <Match when={props.state.kind === 'declined'}>
          <FailureNotice
            actions={
              <Button
                type="button"
                variant="secondary"
                size="sm"
                onClick={() => props.onUpdateCard()}
              >
                {t('agentCreator.updateCard')}
              </Button>
            }
          >
            {t('agentCreator.declined')}
          </FailureNotice>
        </Match>
        <Match when={props.state.kind === 'no_room'}>
          <FailureNotice>{t('agentCreator.noRoom')}</FailureNotice>
        </Match>
        <Match when={props.state.kind === 'added' ? props.state : undefined}>
          {(added) => (
            <FailureNotice>
              {t('agentCreator.addedNotOpened', { name: added().agent.name })}
            </FailureNotice>
          )}
        </Match>
        <Match when={props.state.kind === 'no_computer'}>
          <FailureNotice>{t('agentCreator.noComputer')}</FailureNotice>
        </Match>
        <Match
          when={props.state.kind === 'refused' ? props.state.reason : undefined}
        >
          {(reason) => <FailureNotice>{refusalText(reason())}</FailureNotice>}
        </Match>
      </Switch>
    </div>
  );
}
