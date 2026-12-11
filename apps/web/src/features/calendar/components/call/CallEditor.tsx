import { t } from '@app/lib/i18n';
import { beginInteraction } from '@app/observability/flow';
import { sheetRowButtonClasses } from '@components/app/mobile/SheetRow';
import CheckIcon from '@icon/system/regular/check.svg';
import { Button, Dropdown } from '@ui';
import {
  createEffect,
  createSignal,
  For,
  type ParentProps,
  Show,
} from 'solid-js';
import {
  availableCalendarCalls,
  type CalendarCall,
  type CalendarCallChoice,
  type CalendarCallKind,
} from '../../core/calendar-call';
import { composerSelectTriggerClasses } from '../composer/parts/ComposerFieldRow';
import {
  ComposerMenuCheck,
  ComposerMenuContent,
} from '../composer/parts/ComposerMenu';
import { ComposerRow } from '../composer/rows/ComposerRow';
import {
  CalendarCallSummary,
  CallChoiceLines,
  CallMark,
  joinCalendarCall,
  soleCalendarCall,
} from './CalendarCallPresentation';

type CallEditorProps = {
  provider?: 'google_meet' | 'microsoft_teams' | 'other' | null;
  macroEnabled: boolean;
  value: CalendarCallChoice;
  hasChoice?: boolean;
  original: CalendarCallChoice;
  /** Offers only keeping the event's call or none, as on an Outlook Teams meeting. */
  keepOrRemoveOnly?: boolean;
  existing?: CalendarCall;
  disabled?: boolean;
  onChange: (choice: CalendarCallChoice) => void;
  /** Start with the choices open, as a gallery shows the open row. */
  defaultOpen?: boolean;
  /**
   * Nothing can be added or changed: the row shows the event's call to copy
   * or join, or nothing when it has none.
   */
  readOnly?: boolean;
  /** A read-only call's event span and account, for Join. */
  join?: { start?: string; end?: string; accountEmail?: string };
};

function createCallChoices(props: CallEditorProps) {
  const available = (): CalendarCallKind[] =>
    props.keepOrRemoveOnly && props.original !== 'none'
      ? [props.original]
      : availableCalendarCalls(props.macroEnabled, props.provider);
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
  /** The call an empty row adds without a menu: its calendar's only one. */
  const direct = () =>
    props.value === 'none' ? soleCalendarCall(available()) : undefined;
  return { available, choices, call, open, changeOpen, choose, direct };
}

/** The composer's call row: the call's mark in the row's icon column. */
function CallRow(props: ParentProps<{ kind: CalendarCallChoice }>) {
  return (
    <ComposerRow
      icon={<CallMark kind={props.kind === 'none' ? undefined : props.kind} />}
    >
      {props.children}
    </ComposerRow>
  );
}

export function DesktopCallEditor(props: CallEditorProps & { wide?: boolean }) {
  const editor = createCallChoices(props);
  let trigger: HTMLButtonElement | undefined;
  let directRow: HTMLButtonElement | undefined;
  // "No meeting link" on a calendar with one call swaps the menu for the
  // direct row. It applies once the menu has closed and handed focus back to
  // its trigger, so focus can then move to the row that replaces it.
  const chooseFromMenu = (choice: CalendarCallChoice) => {
    if (choice !== 'none' || !soleCalendarCall(editor.available())) {
      editor.choose(choice);
      return;
    }
    editor.changeOpen(false);
    requestAnimationFrame(() => {
      editor.choose(choice);
      directRow?.focus({ preventScroll: true });
    });
  };

  return (
    <Show
      when={!props.readOnly}
      fallback={
        <Show when={props.value !== 'none'}>
          <CallRow kind={props.value}>
            <CalendarCallSummary
              choice={props.value}
              call={editor.call()}
              start={props.join?.start}
              end={props.join?.end}
              accountEmail={props.join?.accountEmail}
            />
          </CallRow>
        </Show>
      }
    >
      <Show when={editor.available().length}>
        <Show
          when={editor.direct()}
          fallback={
            <Dropdown
              open={editor.open()}
              onOpenChange={editor.changeOpen}
              // A menu open from the start must not take the page from the rest.
              modal={!props.defaultOpen}
              placement="bottom-start"
            >
              <CallRow kind={props.value}>
                <CalendarCallSummary
                  choice={props.value}
                  call={editor.call()}
                  available={editor.available()}
                  editable
                  disabled={props.disabled}
                  trigger={(content, label) => (
                    <Dropdown.Trigger
                      ref={(element: HTMLButtonElement) => {
                        trigger = element;
                      }}
                      data-composer-call=""
                      variant="row"
                      size="md"
                      class={composerSelectTriggerClasses(
                        'h-auto min-h-9 flex-col items-start justify-center gap-0 whitespace-normal py-1 text-left keyboard:focus-visible:outline-none'
                      )}
                      fullWidth
                      aria-label={label()}
                      disabled={props.disabled}
                    >
                      {content}
                    </Dropdown.Trigger>
                  )}
                />
              </CallRow>
              <ComposerMenuContent>
                <Dropdown.RadioGroup
                  value={props.hasChoice === false ? undefined : props.value}
                >
                  <For each={editor.choices()}>
                    {(choice) => (
                      <Dropdown.RadioItem
                        value={choice}
                        closeOnSelect
                        onSelect={() => chooseFromMenu(choice)}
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
          }
        >
          {(kind) => (
            // The calendar's only call: the row adds it, with no menu to open.
            <CallRow kind="none">
              <CalendarCallSummary
                choice="none"
                available={editor.available()}
                editable
                disabled={props.disabled}
                triggerRef={(element) => {
                  directRow = element;
                }}
                onOpen={() => {
                  editor.choose(kind());
                  // The added call's row is the menu trigger now: keep focus there.
                  trigger?.focus({ preventScroll: true });
                }}
              />
            </CallRow>
          )}
        </Show>
      </Show>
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
    <Show
      when={!props.readOnly}
      fallback={
        <Show when={props.value !== 'none'}>
          <CalendarCallSummary
            choice={props.value}
            call={editor.call()}
            start={props.join?.start}
            end={props.join?.end}
            accountEmail={props.join?.accountEmail}
            trigger={(content, label, tabIndex) => (
              <Button
                variant="row"
                size="lg"
                class={sheetRowButtonClasses(
                  'grid h-auto grid-cols-[18px_minmax(0,1fr)] items-start gap-x-3 whitespace-normal px-3 py-1.5 text-left'
                )}
                fullWidth
                tabIndex={tabIndex()}
                aria-label={label()}
                onClick={() => {
                  const call = editor.call();
                  if (call) joinCalendarCall(call, props.join?.accountEmail);
                }}
              >
                <PhoneCallMark kind={props.value} />
                {content}
              </Button>
            )}
          />
        </Show>
      }
    >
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
            disabled={props.disabled}
            // The sheet's row: 44px, the mark in its icon column, so the press spans it.
            trigger={(content, label) => (
              <Button
                ref={(element: HTMLButtonElement) => {
                  trigger = element;
                }}
                data-composer-call=""
                variant="row"
                size="lg"
                class={sheetRowButtonClasses(
                  'grid h-auto grid-cols-[18px_minmax(0,1fr)] items-start gap-x-3 whitespace-normal px-3 py-1.5 text-left'
                )}
                fullWidth
                disabled={props.disabled}
                aria-label={label()}
                aria-expanded={editor.direct() ? undefined : editor.open()}
                onClick={() => {
                  const kind = editor.direct();
                  // The calendar's only call: the row adds it, with no choices.
                  if (kind) editor.choose(kind);
                  else editor.changeOpen(!editor.open());
                }}
              >
                <PhoneCallMark kind={props.value} />
                {content}
              </Button>
            )}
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
                    size="lg"
                    class={sheetRowButtonClasses(
                      'h-auto flex-col items-start justify-center gap-0 whitespace-normal px-3 py-1.5 text-left'
                    )}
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
                        when={
                          props.hasChoice !== false && props.value === choice
                        }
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
    </Show>
  );
}

/** A sheet row's call mark, in its 18px icon column on its first line. */
function PhoneCallMark(props: { kind: CalendarCallChoice }) {
  return (
    <span class="flex h-[22px] items-center justify-center">
      <CallMark kind={props.kind === 'none' ? undefined : props.kind} />
    </span>
  );
}
