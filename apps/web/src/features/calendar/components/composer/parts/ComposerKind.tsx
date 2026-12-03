import { t } from '@app/lib/i18n';
import { Tabs } from '@ui';
import { Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { useComposerTaskTab } from '../../../context/composer-task-tab-context';

type ComposerKindValue = 'default' | 'task' | 'out_of_office';

/** Creation choices stay beneath the title, never in the draggable header. */
export function ComposerKind(props: { f3?: boolean; disabled?: boolean } = {}) {
  const model = useCalendarComposer();
  const taskTab = useComposerTaskTab();
  const options = () => [
    { value: 'default' as const, label: t('calendar.eventKindEvent') },
    ...(taskTab?.available()
      ? [{ value: 'task' as const, label: t('calendar.eventKindTask') }]
      : []),
    {
      value: 'out_of_office' as const,
      label: t('calendar.eventKindOutOfOffice'),
    },
  ];
  const value = (): ComposerKindValue =>
    taskTab?.active() ? 'task' : model.controller.eventKind();
  const choose = (next: ComposerKindValue) => {
    if (next === 'task') {
      taskTab?.setActive(true);
      return;
    }
    taskTab?.setActive(false);
    model.controller.setEventKind(next);
  };
  return (
    <Show when={!model.isEdit()}>
      <Tabs<ComposerKindValue>
        aria-label={t('calendar.eventKind')}
        options={options()}
        value={value()}
        onChange={choose}
        disabled={
          props.disabled || model.formIsDisabled() || model.detailsLocked()
        }
        variant={props.f3 ? 'choices-filled' : 'choices'}
        wrap
        touch="pills"
        size={props.f3 ? 'md' : 'sm'}
      />
    </Show>
  );
}
