import { t } from '@app/lib/i18n';
import { useOptionalUserContext } from '@core/context/user';
import type { CalendarCapabilities } from '@service-calendar/generated/schemas/calendarCapabilities';
import { For, Show } from 'solid-js';
import { createComposerConference } from '../../../primitives/create-composer-conference';
import { focusFirstControl } from '../../../utils/composer-focus';
import {
  composerConferenceLink,
  keptConferenceName,
} from '../../../utils/conference-link';
import { useCalendarConferencePreference } from '../../../utils/preferences';
import type { EventEditorConferenceChoice } from '../event-form-model';
import {
  CONFERENCE_STUBS,
  ComposerCallActions,
  ComposerCallButton,
  ComposerCallIcon,
  ComposerCallText,
} from './ComposerCallContent';

export interface ComposerConferenceProps {
  provider?: CalendarCapabilities['conferenceProvider'];
  value: EventEditorConferenceChoice;
  original: EventEditorConferenceChoice;
  existing?: { url: string; accountEmail?: string };
  canKeepExisting: boolean;
  keepOrRemoveOnly?: boolean;
  onChange: (value: EventEditorConferenceChoice) => void;
  disabled?: boolean;
  wide?: boolean;
}

export function ComposerConference(props: ComposerConferenceProps) {
  const user = useOptionalUserContext();
  const preference = useCalendarConferencePreference(() => user?.userId());
  let summary: HTMLButtonElement | undefined;
  let choices: HTMLDivElement | undefined;
  const conference = createComposerConference({
    provider: () => props.provider,
    value: () => props.value,
    canKeepExisting: () => props.canKeepExisting,
    keepOrRemoveOnly: () => props.keepOrRemoveOnly ?? false,
    keptOtherProvider: () => props.original === 'existing',
    disabled: () => props.disabled ?? false,
    onChange: (value) => {
      props.onChange(value);
      preference.remember(value);
    },
  });
  const open = conference.opened;
  const setOpen = (value: boolean) =>
    value ? conference.open() : conference.close();
  const link = (value: EventEditorConferenceChoice) =>
    composerConferenceLink(value, props.original, props.existing?.url);
  const label = (value: EventEditorConferenceChoice) => {
    if (value === 'none') return t('calendar.addMeetingLink');
    if (value === 'existing')
      return (
        keptConferenceName(props.existing?.url ?? '') ??
        t('calendar.currentConferencing')
      );
    return (
      conference.choices().find((choice) => choice.value === value)?.label ??
      value
    );
  };
  const detail = (value: EventEditorConferenceChoice) => {
    if (value === 'none') {
      if (open()) return undefined;
      return conference
        .choices()
        .filter((choice) => choice.value !== 'none')
        .map((choice) => label(choice.value))
        .join(', ');
    }
    return link(value)?.replace(/^https?:\/\//, '') ?? CONFERENCE_STUBS[value];
  };
  const orderedChoices = () => {
    const selected = conference
      .choices()
      .find(
        (choice) => choice.value === props.value && choice.value !== 'none'
      );
    return selected
      ? [
          selected,
          ...conference.choices().filter((choice) => choice !== selected),
        ]
      : conference.choices();
  };
  const close = () => {
    setOpen(false);
    summary?.focus({ preventScroll: true });
  };
  const content = (value: EventEditorConferenceChoice, title: string) => (
    <span class="flex min-w-0 flex-1 items-start gap-3">
      <ComposerCallIcon
        choice={value}
        url={props.existing?.url}
        empty={value === 'none' && !open()}
      />
      <span
        class="flex min-h-8 min-w-0 flex-1 items-center py-1 pl-3"
        classList={{ 'pr-1.5': !!link(value), 'pr-2.5': !link(value) }}
      >
        <ComposerCallText
          title={title}
          detail={detail(value)}
          empty={value === 'none' && !open()}
          placeholder={value !== 'none' && !link(value)}
        />
      </span>
    </span>
  );
  const actions = (value: EventEditorConferenceChoice) => (
    <Show when={link(value)}>
      {(url) => (
        <span class="relative">
          <ComposerCallActions
            url={url()}
            accountEmail={props.existing?.accountEmail}
          />
        </span>
      )}
    </Show>
  );
  return (
    <div
      class={props.wide ? 'calendar-composer-section min-w-0' : '-mx-4 min-w-0'}
      onKeyDown={(event) => {
        if (!open()) return;
        if (event.key === 'Escape') {
          event.preventDefault();
          event.stopPropagation();
          close();
          return;
        }
        const buttons = Array.from(
          choices?.querySelectorAll<HTMLButtonElement>('[data-call-choice]') ??
            []
        );
        const index =
          event.target instanceof HTMLButtonElement
            ? buttons.indexOf(event.target)
            : -1;
        if (index < 0) return;
        let next: number;
        if (event.key === 'ArrowDown') next = (index + 1) % buttons.length;
        else if (event.key === 'ArrowUp')
          next = (index + buttons.length - 1) % buttons.length;
        else if (event.key === 'Home') next = 0;
        else if (event.key === 'End') next = buttons.length - 1;
        else return;
        event.preventDefault();
        event.stopPropagation();
        buttons[next]?.focus({ preventScroll: true });
      }}
    >
      <Show
        when={open()}
        fallback={
          <div class="relative isolate flex min-w-0 items-center gap-1 px-6 py-3 hover:bg-hover">
            <ComposerCallButton
              hint={[label(props.value), detail(props.value)]
                .filter(Boolean)
                .join('\n')}
              ref={summary}
              type="button"
              class="flex min-w-0 flex-1 text-left before:absolute before:-z-10 before:inset-0 before:content-[''] keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
              disabled={props.disabled}
              aria-label={`${t('calendar.conferencing')}: ${label(props.value)}`}
              aria-expanded={false}
              onClick={() => {
                setOpen(true);
                if (choices) focusFirstControl(choices);
              }}
            >
              {content(props.value, label(props.value))}
            </ComposerCallButton>
            {actions(props.value)}
          </div>
        }
      >
        <div
          ref={choices}
          role="group"
          aria-label={t('calendar.conferencing')}
          class="flex flex-col gap-0.5 px-3 py-3"
        >
          <For each={orderedChoices()}>
            {(choice) => (
              <div
                class="relative isolate flex min-w-0 items-center gap-1 rounded-lg px-3"
                classList={{
                  'bg-accent-bg ring-1 ring-inset ring-accent/30':
                    props.value === choice.value,
                  'hover:bg-hover': props.value !== choice.value,
                }}
              >
                <ComposerCallButton
                  hint={[
                    choice.value === 'existing'
                      ? label(choice.value)
                      : choice.label,
                    detail(choice.value),
                  ]
                    .filter(Boolean)
                    .join('\n')}
                  type="button"
                  data-call-choice
                  class="flex min-w-0 flex-1 text-left before:absolute before:-z-10 before:inset-0 before:content-[''] keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted"
                  aria-pressed={props.value === choice.value}
                  disabled={props.disabled}
                  onClick={() => {
                    conference.choose(choice.value);
                    close();
                  }}
                >
                  {content(
                    choice.value,
                    choice.value === 'existing'
                      ? label(choice.value)
                      : choice.label
                  )}
                </ComposerCallButton>
                {actions(choice.value)}
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
