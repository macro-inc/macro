import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { Tabs } from '@ui';
import { onMount, Show } from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { useComposerTaskTab } from '../../../context/composer-task-tab-context';

type ComposerKindValue = 'default' | 'task' | 'out_of_office';

/** Creation choices stay beneath the title, never in the draggable header. */
export function ComposerKind(props: { f3?: boolean; disabled?: boolean } = {}) {
  const model = useCalendarComposer();
  const taskTab = useComposerTaskTab();
  let group: HTMLElement | undefined;
  // A choice is made by the keys unless a pointer pressed the choices since
  // the last key: arrows and Space keep focus on the choices.
  let pointer = false;
  onMount(() => {
    if (taskTab?.choicesKeepFocus())
      group
        ?.querySelector<HTMLInputElement>('input:checked')
        ?.focus({ preventScroll: true });
  });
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
    const interaction = beginInteraction('calendar.composer.kind.select');
    try {
      const byKeys = !pointer;
      if (next === 'task') {
        taskTab?.setActive(true, byKeys);
        return;
      }
      // The kind first: the fields mount with it chosen, so it takes the focus.
      model.controller.setEventKind(next);
      taskTab?.setActive(false, byKeys);
    } finally {
      interaction.end();
    }
  };
  return (
    <Show when={!model.isEdit()}>
      <Tabs<ComposerKindValue>
        ref={(element) => {
          group = element;
          element.addEventListener('pointerdown', () => {
            pointer = true;
          });
          element.addEventListener('keydown', () => {
            pointer = false;
          });
        }}
        aria-label={t('calendar.eventKind')}
        options={options()}
        value={value()}
        onChange={choose}
        disabled={
          props.disabled || model.formIsDisabled() || model.detailsLocked()
        }
        // The chosen kind is a value: accent, like other form choices.
        variant={props.f3 ? 'choices-filled' : 'choices'}
        wrap
        touch="pills"
        size={props.f3 ? 'md' : 'sm'}
      />
    </Show>
  );
}
