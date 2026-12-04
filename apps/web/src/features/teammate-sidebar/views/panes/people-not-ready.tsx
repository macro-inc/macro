import { t } from '@app/lib/i18n';
import { Match, Switch } from 'solid-js';
import type { PeopleRead } from '../../context/people-source';
import { PaneError, PaneMessage } from './pane-states';

/**
 * Why a read of the teammate's computer shows no records: it is asleep
 * (never woken for this), runs a version too old to answer, isn't there to
 * read yet (no computer, stopped, or the read isn't served), or can't be
 * reached, which alone offers Try again, like a failed request.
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
      <Match when={props.read.state === 'notYet'}>
        <PaneMessage
          title={t('teammatePeople.notYetTitle', { name: props.agentName })}
          description={t('teammatePeople.notYetDescription', {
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
