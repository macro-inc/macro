import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import GearIcon from '@icon/system/regular/gear-six.svg';
import { Dropdown } from '@ui';
import { Show } from 'solid-js';
import { useGantt } from './gantt-context';

function SettingOption(props: { value: string; children: string }) {
  return (
    <Dropdown.RadioItem value={props.value} closeOnSelect={false}>
      <span class="flex-1">{props.children}</span>
      <Dropdown.ItemIndicator>
        <CheckIcon class="size-3.5 text-ink" />
      </Dropdown.ItemIndicator>
    </Dropdown.RadioItem>
  );
}

/** Period changes zoom; grid settings only change calendar decoration, and hours zoom draws its own. */
export function GanttSettings() {
  const gantt = useGantt();
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="secondary"
        size="icon-md"
        aria-label={gantt.say(() => t('tasksView.timelineSettings'))}
        tooltip={gantt.say(() => t('tasksView.timelineSettings'))}
      >
        <GearIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="w-60 max-w-[calc(100vw-1rem)]">
        <Dropdown.Group>
          <Dropdown.GroupLabel>
            {gantt.say(() => t('tasksView.timelinePeriod'))}
          </Dropdown.GroupLabel>
          <Dropdown.RadioGroup
            value={gantt.scale()}
            onChange={(value) => {
              if (
                value === 'hour' ||
                value === 'day' ||
                value === 'week' ||
                value === 'month'
              ) {
                gantt.setScale(value);
              }
            }}
          >
            <Show when={gantt.hours()}>
              <SettingOption value="hour">
                {gantt.say(() => t('tasksView.timelineHours'))}
              </SettingOption>
            </Show>
            <SettingOption value="day">
              {gantt.say(() => t('tasksView.timelineDay'))}
            </SettingOption>
            <SettingOption value="week">
              {gantt.say(() => t('tasksView.timelineWeek'))}
            </SettingOption>
            <SettingOption value="month">
              {gantt.say(() => t('tasksView.timelineMonth'))}
            </SettingOption>
          </Dropdown.RadioGroup>
        </Dropdown.Group>
        <Dropdown.Group>
          <Dropdown.GroupLabel>
            {gantt.say(() => t('tasksView.timelineGridSpacing'))}
          </Dropdown.GroupLabel>
          <Dropdown.CheckboxItem
            checked={gantt.gridVisible()}
            onChange={gantt.setGridVisible}
            closeOnSelect={false}
          >
            <span class="flex-1">
              {gantt.say(() => t('tasksView.timelineShowGridLines'))}
            </span>
          </Dropdown.CheckboxItem>
          <Dropdown.RadioGroup
            value={gantt.gridScale()}
            onChange={(value) => {
              if (value === 'day' || value === 'week' || value === 'month') {
                gantt.setGridScale(value);
              }
            }}
          >
            <SettingOption value="day">
              {gantt.say(() => t('tasksView.timelineDaily'))}
            </SettingOption>
            <SettingOption value="week">
              {gantt.say(() => t('tasksView.timelineWeekly'))}
            </SettingOption>
            <SettingOption value="month">
              {gantt.say(() => t('tasksView.timelineMonthly'))}
            </SettingOption>
          </Dropdown.RadioGroup>
        </Dropdown.Group>
        <Dropdown.Group>
          <Dropdown.GroupLabel>
            {gantt.say(() => t('tasksView.timelineLineStyle'))}
          </Dropdown.GroupLabel>
          <Dropdown.RadioGroup
            value={gantt.gridStyle()}
            onChange={(value) => {
              if (value === 'solid' || value === 'dashed') {
                gantt.setGridStyle(value);
              }
            }}
          >
            <SettingOption value="solid">
              {gantt.say(() => t('tasksView.timelineSolid'))}
            </SettingOption>
            <SettingOption value="dashed">
              {gantt.say(() => t('tasksView.timelineDashed'))}
            </SettingOption>
          </Dropdown.RadioGroup>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
