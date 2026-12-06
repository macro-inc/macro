import { t } from '@app/lib/i18n';
import ClockIcon from '@icon/system/regular/clock.svg';
import FlagIcon from '@icon/system/regular/flag.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Tabs } from '@ui';
import { createMemo, type JSX, Match, onMount, Show, Switch } from 'solid-js';
import type { TaskDropChoice } from '../../core/task-drop';
import {
  ComposerFieldRow,
  composerFieldButtonClasses,
} from '../composer/parts/ComposerFieldRow';
import { ComposerHeader } from '../composer/parts/ComposerHeader';

/**
 * What a task dropped on a time asks, in the slot popover's layout: its title,
 * Plan time or Due date, what the choice sets, and the button that sets it.
 * The checked choice takes the keyboard when it opens, so the arrows switch
 * the choice and Enter sets it.
 */
export function TaskDropChoices(props: {
  titleId: string;
  title: string;
  choice: TaskDropChoice;
  onChoose: (choice: TaskDropChoice) => void;
  /** Why the time can't be planned; Plan time is off then. */
  planRefusal?: string;
  /** The planned time, as the slot popover names a slot. */
  planWhen: string;
  /** The due date the drop sets, and the one it replaces. */
  due: { next: string; previous?: string };
  error?: string;
  pending: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}): JSX.Element {
  let choices: HTMLElement | undefined;
  onMount(() =>
    choices
      ?.querySelector<HTMLInputElement>('input:checked')
      ?.focus({ preventScroll: true })
  );
  // Rebuilt only when Plan time turns on or off: new options remount the
  // choices and take the keyboard off the checked one.
  const planOff = createMemo(() => props.planRefusal !== undefined);
  const options = createMemo(() => [
    {
      value: 'plan' as const,
      label: t('calendar.taskDropPlan'),
      disabled: planOff(),
    },
    { value: 'due' as const, label: t('calendar.taskDropDue') },
  ]);
  return (
    <>
      <ComposerHeader f3>
        <div class="flex-1" />
        <Button
          variant="ghost"
          size="icon-md"
          aria-label={t('common.close')}
          onClick={props.onCancel}
        >
          <XIcon class="size-4" />
        </Button>
      </ComposerHeader>
      <div class="flex min-h-0 flex-1 flex-col gap-2.5 px-6 pt-1 pb-3">
        <div class="flex flex-col gap-1">
          <h2
            id={props.titleId}
            class="pl-8 pt-0.5 text-2xl font-semibold leading-8 wrap-anywhere"
          >
            {props.title || t('calendar.untitledTask')}
          </h2>
          <div class="pl-8 pt-1">
            <Tabs<TaskDropChoice>
              ref={(element) => {
                choices = element;
              }}
              aria-label={t('calendar.taskDropChoice')}
              options={options()}
              value={props.choice}
              onChange={props.onChoose}
              disabled={props.pending}
              variant="choices-filled"
              wrap
              touch="pills"
              size="md"
            />
          </div>
        </div>
        <Switch>
          <Match when={props.choice === 'plan'}>
            <ComposerFieldRow size="md" icon={<ClockIcon class="size-4.5" />}>
              <span class="flex min-h-8 items-center pl-3 text-sm">
                {props.planWhen}
              </span>
            </ComposerFieldRow>
          </Match>
          <Match when={props.choice === 'due'}>
            <ComposerFieldRow size="md" icon={<FlagIcon class="size-4.5" />}>
              <span class="flex min-h-8 flex-wrap items-center gap-x-2 pl-3 text-sm">
                <Show when={props.due.previous}>
                  {(previous) => (
                    <>
                      <s class="text-ink-muted" aria-hidden="true">
                        {previous()}
                      </s>
                      <span class="sr-only">
                        {t('calendar.taskDropDueWas', { date: previous() })}
                      </span>
                    </>
                  )}
                </Show>
                <span>{props.due.next}</span>
              </span>
            </ComposerFieldRow>
          </Match>
        </Switch>
        <Show when={props.planRefusal}>
          {(reason) => <p class="pl-8 text-sm text-ink-muted">{reason()}</p>}
        </Show>
        <Show when={props.error}>
          {(message) => (
            <p role="alert" class="pl-8 text-sm text-failure">
              {message()}
            </p>
          )}
        </Show>
      </div>
      <div class="flex shrink-0 items-center gap-2 border-t border-divider py-4 pr-4 pl-2">
        <div class="flex-1" />
        <div class="flex items-center gap-1">
          <Button
            variant="ghost"
            size="md"
            class={composerFieldButtonClasses()}
            disabled={props.pending}
            onClick={props.onCancel}
          >
            {t('common.cancel')}
          </Button>
          <Button
            variant="primary"
            size="md"
            class={composerFieldButtonClasses()}
            disabled={props.pending}
            onClick={props.onConfirm}
          >
            {props.choice === 'plan'
              ? t('calendar.planTask')
              : t('calendar.setDueDate')}
          </Button>
        </div>
      </div>
    </>
  );
}
