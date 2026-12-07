import { t } from '@app/lib/i18n';
import CursorIcon from '@icon/system/regular/cursor.svg';
import LockIcon from '@icon/system/regular/lock.svg';
import StopIcon from '@icon/system/regular/stop.svg';
import { Button } from '@ui/components/Button';
import { Match, Show, Switch } from 'solid-js';
import { ControlLostBanner } from '../../components/control-lost-banner';
import type { AgentScreenModel } from './agent-screen-model';
import { ScreenNotice } from './screen-notice';

/**
 * Under the picture on desktop, in the screen split and in an agent
 * teammate's sidebar alike: take over or hand back, stop watching, and what
 * happened to control. `onHandBack` opens the caller's confirmation.
 */
export function ScreenControls(props: {
  model: AgentScreenModel;
  onHandBack: () => void;
}) {
  const session = () => props.model.session;
  const live = () => session().store.status.kind === 'live';
  // Stopped, refused, gone, asleep or still starting: the overlay's own
  // action (or its wait) is the way back, and there is nothing to take over.
  const over = () => {
    const kind = session().store.status.kind;
    return (
      kind === 'ended' ||
      kind === 'denied' ||
      kind === 'asleep' ||
      kind === 'waking'
    );
  };
  const driver = () => session().store.server?.driver;

  return (
    <>
      <div class="flex flex-wrap items-center gap-2">
        <Switch>
          <Match when={over()}>
            <span />
          </Match>
          <Match when={session().drivingMe()}>
            <Button size="sm" variant="primary" onClick={props.onHandBack}>
              {t('agentScreen.handBack')}
            </Button>
          </Match>
          <Match when={session().resumingDrive()}>
            {/* A dropped drive is being won back: still the driver's controls. */}
            <Button size="sm" variant="primary" disabled>
              {t('agentScreen.handBack')}
            </Button>
          </Match>
          <Match
            when={session().drivingElsewhere() || session().drivingInThisTab()}
          >
            {/* The harness takes a hand-back from any tab of the driver. */}
            <Show when={props.model.canDrive()}>
              <Button
                size="sm"
                variant="primary"
                disabled={!live()}
                loading={session().store.takingOver}
                onClick={() => session().takeOver()}
              >
                <CursorIcon class="size-4" />
                {t('agentScreen.takeOverHere')}
              </Button>
            </Show>
            <Button
              size="sm"
              variant="secondary"
              disabled={!live()}
              onClick={props.onHandBack}
            >
              {t('agentScreen.handBack')}
            </Button>
          </Match>
          <Match when={driver()}>
            {/* Someone else drives; the pill above says who. */}
            <span />
          </Match>
          <Match when={!props.model.canDrive()}>
            <Button
              size="sm"
              variant="secondary"
              disabled
              tooltip={t('agentScreen.onlyManagersCanTakeOver')}
            >
              <LockIcon class="size-4" />
              {t('agentScreen.takeOver')}
            </Button>
          </Match>
          <Match when={props.model.canDrive()}>
            <Button
              size="sm"
              variant="primary"
              disabled={!live()}
              loading={session().store.takingOver}
              onClick={() => session().takeOver()}
            >
              <CursorIcon class="size-4" />
              {session().store.takingOver
                ? t('agentScreen.takingOver')
                : t('agentScreen.takeOver')}
            </Button>
          </Match>
        </Switch>
        <span class="grow" />
        <Show when={live()}>
          <Button size="sm" variant="ghost" onClick={() => session().stop()}>
            <StopIcon class="size-4" />
            {t('agentScreen.stopWatching')}
          </Button>
        </Show>
      </div>

      <ControlLostBanner
        state={session().controlLost()}
        driverName={props.model.driverName()}
        agentName={props.model.agentName()}
        onTakeOver={
          props.model.canDrive() ? () => session().takeOver() : undefined
        }
        onDismiss={() => session().dismissControlLost()}
      />
      <ScreenNotice notice={session().store.notice} />
    </>
  );
}
