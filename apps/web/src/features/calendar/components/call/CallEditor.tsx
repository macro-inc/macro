import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import CheckIcon from '@icon/system/regular/check.svg';
import { Button, Dropdown } from '@ui';
import { createEffect, createSignal, For, Show } from 'solid-js';
import {
  availableCalendarCalls,
  type CalendarCall,
  type CalendarCallChoice,
} from '../../core/calendar-call';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
} from '../composer/parts/ComposerMenu';
import {
  CalendarCallSummary,
  CallChoiceLines,
  CallMark,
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
  /** Start with the choices open, as a gallery shows the open row. */
  defaultOpen?: boolean;
};

function createCallChoices(props: CallEditorProps) {
  const available = () =>
    availableCalendarCalls(props.macroEnabled, props.provider);
  const choices = (): CalendarCallChoice[] => [...available(), 'none'];
  const call = () =>
    props.original === props.value ? props.existing : undefined;
  const [open, setOpen] = createSignal(props.defaultOpen ?? false);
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
        // A menu open from the start must not take the page from the rest.
        modal={!props.defaultOpen}
        placement="bottom-start"
      >
        <CalendarCallSummary
          choice={props.value}
          call={editor.call()}
          available={editor.available()}
          editable
          disabled={props.disabled}
          trigger={(content, label) => (
            <Dropdown.Trigger
              variant="row"
              size="summary"
              fullWidth
              aria-label={label()}
              disabled={props.disabled}
            >
              {content}
            </Dropdown.Trigger>
          )}
        />
        <ComposerMenuContent>
          <Dropdown.RadioGroup
            value={props.hasChoice === false ? undefined : props.value}
          >
            <For each={editor.choices()}>
              {(choice) => (
                <Dropdown.RadioItem
                  value={choice}
                  closeOnSelect
                  onSelect={() => editor.choose(choice)}
                >
                  <CallMark kind={choice} />
                  <CallChoiceLines
                    choice={choice}
                    call={editor.call()}
                    noneLabel={t('calendar.noMeetingLink')}
                  />
                  <ComposerMenuCheck />
                </Dropdown.RadioItem>
              )}
            </For>
          </Dropdown.RadioGroup>
        </ComposerMenuContent>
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
          available={editor.available()}
          editable
          showMark={false}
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
            class="flex flex-col gap-1 pt-1"
          >
            <For each={editor.choices()}>
              {(choice) => (
                <Button
                  variant="row"
                  size="summary"
                  fullWidth
                  aria-pressed={
                    props.hasChoice !== false && props.value === choice
                  }
                  onClick={() => {
                    editor.choose(choice);
                    trigger?.focus({ preventScroll: true });
                  }}
                >
                  <span class="flex w-full min-w-0 items-center gap-3">
                    <CallMark kind={choice} />
                    <CallChoiceLines
                      choice={choice}
                      call={editor.call()}
                      noneLabel={t('calendar.noMeetingLink')}
                    />
                    <Show
                      when={props.hasChoice !== false && props.value === choice}
                    >
                      <CheckIcon class="size-3.5 shrink-0 text-accent" />
                    </Show>
                  </span>
                </Button>
              )}
            </For>
          </div>
        </Show>
      </div>
    </Show>
  );
}
