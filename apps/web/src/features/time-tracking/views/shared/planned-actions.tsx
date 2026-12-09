import { t } from '@app/lib/i18n';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { Dropdown } from '@ui';
import { type JSX, Show } from 'solid-js';
import { hasStarted } from '../../core/planned-days';
import type { TaskPlanning } from '../../primitives/create-task-planning';
import type { PlannedSession } from '../../queries/planned-sessions';
import { reportWrite } from './report-write';

/**
 * A planned session's menu. Removing takes only the session being yours;
 * logging it, once it has started, takes edit access to the task, as logging
 * any time does.
 */
export function PlannedActions(props: {
  session: PlannedSession;
  planning: Pick<TaskPlanning, 'log' | 'remove'>;
  canEdit: boolean;
}): JSX.Element {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="icon-sm"
        class="shrink-0"
        aria-label={t('timeTracking.plannedActions')}
      >
        <DotsThreeIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-40" portalScope="local">
        <Show when={props.canEdit && hasStarted(props.session, new Date())}>
          <Dropdown.Item
            onSelect={() =>
              reportWrite(
                props.planning.log(props.session),
                t('timeTracking.logPlannedFailed')
              )
            }
          >
            {t('timeTracking.logPlanned')}
          </Dropdown.Item>
        </Show>
        <Dropdown.Item
          onSelect={() =>
            reportWrite(
              props.planning.remove(props.session),
              t('timeTracking.removePlannedFailed')
            )
          }
        >
          {t('timeTracking.removePlanned')}
        </Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  );
}
