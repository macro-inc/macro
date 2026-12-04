import { t } from '@app/lib/i18n';
import { Match, Switch } from 'solid-js';
import type { PeopleRead } from '../../context/people-source';
import { PaneError, PaneMessage } from './pane-states';

/**
 * Why a read of the teammate's computer shows no records: it is asleep
 * (never woken for this), runs a version too old to answer, or can't be
 * reached, which offers Retry like a failed request.
 */
export function PeopleNotReady(props: {
  read: PeopleRead<unknown>;
  agentName: string;
  onRetry: () => void;
}) {
  return (
    <Switch>
      <Match when={props.read.state === 'asleep'}>
        <PaneMessage
          title={t('teammatePeople.asleepTitle', { name: props.agentName })}
          description={t('teammatePeople.asleepDescription', {
            name: props.agentName,
          })}
        />
      </Match>
      <Match when={props.read.state === 'outdated'}>
        <PaneMessage
          title={t('teammatePeople.outdatedTitle', { name: props.agentName })}
          description={t('teammatePeople.outdatedDescription', {
            name: props.agentName,
          })}
        />
      </Match>
      <Match when={props.read.state === 'unavailable'}>
        <PaneError
          title={t('teammatePeople.failed', { name: props.agentName })}
          onRetry={() => props.onRetry()}
        />
      </Match>
    </Switch>
  );
}
