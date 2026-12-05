import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CheckIcon from '@icon/system/regular/check.svg';
import { Dropdown, MenuLayer } from '@ui';
import { createEffect, createSignal, For, Show } from 'solid-js';
import {
  availableCalendarCalls,
  type CalendarCall,
  type CalendarCallChoice,
} from '../../core/calendar-call';
import { closeMenuWithoutCreatingEvent } from '../../utils/open-event-outside-press';
import {
  CalendarCallSummary,
  CallMark,
  callName,
} from './CalendarCallPresentation';

type CallEditorProps = {
  provider?: 'google_meet' | 'microsoft_teams' | 'other' | null;
  macroEnabled: boolean;
  value: CalendarCallChoice;
  hasChoice?: boolean;
  original: CalendarCallChoice;
  existing?: CalendarCall;
  disabled?: boolean;
  onChange: (choice: CalendarCallChoice) => void;
};

function createCallChoices(props: CallEditorProps) {
  const available = () =>
    availableCalendarCalls(props.macroEnabled, props.provider);
  const choices = (): CalendarCallChoice[] => [...available(), 'none'];
  const call = () =>
    props.original === props.value ? props.existing : undefined;
  const [open, setOpen] = createSignal(false);
  createEffect(() => {
    if (props.disabled) setOpen(false);
  });
  const changeOpen = (next: boolean) => {
    if (props.disabled) return;
    const interaction =
      next && !open() ? beginInteraction('calendar.call.open') : undefined;
    try {
      setOpen(next);
    } finally {
      interaction?.end();
    }
  };
  const choose = (choice: CalendarCallChoice) => {
    if (props.disabled) return;
    const interaction = beginInteraction('calendar.call.choose', {
      attributes: { 'calendar.call.kind': choice },
    });
    try {
      props.onChange(choice);
      setOpen(false);
    } finally {
      interaction.end();
    }
  };
  return { available, choices, call, open, changeOpen, choose };
}

export function DesktopCallEditor(props: CallEditorProps & { wide?: boolean }) {
  const editor = createCallChoices(props);
  return (
    <Show when={editor.available().length}>
      <Dropdown
        open={editor.open()}
        onOpenChange={editor.changeOpen}
        placement="bottom-start"
      >
        <CalendarCallSummary
          choice={props.value}
          call={editor.call()}
          editable
          disabled={props.disabled}
          renderTrigger={(content, className, label) => (
            <Dropdown.Trigger
              as="button"
              class={className}
              aria-label={label}
              disabled={props.disabled}
            >
              {content}
            </Dropdown.Trigger>
          )}
        />
        <MenuLayer>
          <Dropdown.Content
            class="min-w-[max(14rem,var(--kb-popper-anchor-width))] w-max max-w-[calc(100vw-2rem)]"
            onPointerDownOutside={closeMenuWithoutCreatingEvent}
          >
            <Dropdown.Group>
              <Dropdown.RadioGroup
                value={props.hasChoice === false ? undefined : props.value}
              >
                <For each={editor.choices()}>
                  {(choice) => (
                    <Dropdown.RadioItem
                      value={choice}
                      class={
                        props.hasChoice !== false && props.value === choice
                          ? 'bg-ink/6'
                          : undefined
                      }
                      closeOnSelect
                      onSelect={() => editor.choose(choice)}
                    >
                      <CallMark kind={choice} />
                      <span class="flex-1">
                        {choice === 'none'
                          ? t('calendar.noMeetingLink')
                          : callName(choice)}
                      </span>
                      <Show
                        when={
                          props.hasChoice !== false && props.value === choice
                        }
                      >
                        <CheckIcon class="size-4 text-ink-muted" />
                      </Show>
                    </Dropdown.RadioItem>
                  )}
                </For>
              </Dropdown.RadioGroup>
            </Dropdown.Group>
          </Dropdown.Content>
        </MenuLayer>
      </Dropdown>
    </Show>
  );
}

export function MobileCallEditor(props: CallEditorProps) {
  const editor = createCallChoices(props);
  let trigger: HTMLButtonElement | undefined;
  const close = () => {
    editor.changeOpen(false);
    trigger?.focus({ preventScroll: true });
  };
  return (
    <Show when={editor.available().length}>
      <div
        onKeyDown={(event) => {
          if (event.key === 'Escape' && editor.open()) {
            event.preventDefault();
            event.stopPropagation();
            close();
          }
        }}
      >
        <CalendarCallSummary
          choice={props.value}
          call={editor.call()}
          editable
          mobile
          disabled={props.disabled}
          expanded={editor.open()}
          triggerRef={(element) => {
            trigger = element;
          }}
          onOpen={() => editor.changeOpen(!editor.open())}
        />
        <Show when={editor.open()}>
          <div
            role="group"
            aria-label={t('calendar.conferencing')}
            class="flex flex-col gap-1 pl-8 pt-1"
          >
            <For each={editor.choices()}>
              {(choice) => (
                <button
                  type="button"
                  aria-pressed={
                    props.hasChoice !== false && props.value === choice
                  }
                  class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left not-touch:hover:bg-ink/6 keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
                  classList={{
                    'bg-ink/6':
                      props.hasChoice !== false && props.value === choice,
                  }}
                  onClick={() => {
                    editor.choose(choice);
                    trigger?.focus({ preventScroll: true });
                  }}
                >
                  <CallMark kind={choice} />
                  <span class="flex-1">
                    {choice === 'none'
                      ? t('calendar.noMeetingLink')
                      : callName(choice)}
                  </span>
                  <Show
                    when={props.hasChoice !== false && props.value === choice}
                  >
                    <CheckIcon class="size-4 text-ink-muted" />
                  </Show>
                </button>
              )}
            </For>
          </div>
        </Show>
      </div>
    </Show>
  );
}
