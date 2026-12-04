import { t } from '@app/lib/i18n';
import { useOptionalUserContext } from '@core/context/user';
import CaretIcon from '@icon/system/regular/caret-down.svg';
import { createMemo, For, Show } from 'solid-js';
import {
  CalendarCallRow,
  CONFERENCE_STUBS,
} from '../../../components/CalendarCallRow';
import type { EventEditorConferenceChoice } from '../../../components/composer/event-form-model';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import { usePhoneComposerMenu } from '../../../context/phone-composer-menu-context';
import { createComposerConference } from '../../../primitives/create-composer-conference';
import {
  composerConferenceLink,
  keptConferenceName,
} from '../../../utils/conference-link';
import { useCalendarConferencePreference } from '../../../utils/preferences';

export function MobileComposerConference() {
  const model = useCalendarComposer();
  const user = useOptionalUserContext();
  const preference = useCalendarConferencePreference(() => user?.userId());
  const menus = usePhoneComposerMenu();
  const original = () => model.controller.initialConferenceChoice();
  const disabled = () => model.fieldIsDisabled('conference');
  const opened = () =>
    menus.when.state.active === 'call' && conference.opened();
  const value = () => model.state().conference;
  const link = (choice: EventEditorConferenceChoice) =>
    composerConferenceLink(choice, original(), model.existingConference()?.url);
  const conference = createComposerConference({
    provider: () => model.capabilities()?.conferenceProvider,
    value,
    canKeepExisting: () => original() === 'existing',
    keptOtherProvider: () => original() === 'existing',
    keepOrRemoveOnly: model.conferenceLocked,
    disabled,
    onChange: (choice) => {
      model.controller.setField('conference', choice);
      preference.remember(choice);
    },
  });
  const label = (choice: EventEditorConferenceChoice) =>
    choice === 'existing'
      ? (keptConferenceName(model.existingConference()?.url ?? '') ??
        t('calendar.currentConferencing'))
      : (conference.choices().find((option) => option.value === choice)
          ?.label ?? t('calendar.addMeetingLink'));
  const detail = (choice: EventEditorConferenceChoice) => {
    if (choice === 'none') {
      if (opened()) return undefined;
      return conference
        .choices()
        .filter((option) => option.value !== 'none')
        .map((option) => label(option.value))
        .join(', ');
    }
    return (
      link(choice)?.replace(/^https?:\/\//, '') ?? CONFERENCE_STUBS[choice]
    );
  };
  const choices = createMemo(() => {
    const selected = conference
      .choices()
      .find((option) => option.value === value() && option.value !== 'none');
    return selected
      ? [
          selected,
          ...conference.choices().filter((option) => option !== selected),
        ]
      : conference.choices();
  });
  return (
    <div>
      {/* Keep the trigger mounted so the shared menu restores focus after choosing. */}
      <div hidden={opened()}>
        <div class="relative isolate flex min-w-0 items-center gap-1 rounded-[20px] px-3 py-2 not-touch:hover:bg-hover">
          <CalendarCallRow
            mobile
            mode="edit"
            choice={value()}
            title={
              value() === 'none' ? t('calendar.addMeetingLink') : label(value())
            }
            detail={detail(value())}
            url={link(value())}
            empty={value() === 'none'}
            placeholder={value() !== 'none' && !link(value())}
            buttonProps={{
              type: 'button',
              class:
                "flex min-w-0 flex-1 text-left before:absolute before:-z-10 before:inset-0 before:content-[''] keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted",
              'aria-label': `${t('calendar.conferencing')}: ${value() === 'none' ? t('calendar.addMeetingLink') : label(value())}`,
              'aria-expanded': opened(),
              disabled: disabled(),
              onClick: (event) => {
                if (menus.when.state.active === 'call') menus.close();
                conference.open();
                menus.open('call', event.currentTarget);
              },
            }}
          />
          <Show when={!link(value())}>
            <CaretIcon class="size-4 shrink-0 self-center text-ink-subtle" />
          </Show>
        </div>
      </div>
      <Show when={opened()}>
        <div
          class="flex flex-col gap-0.5"
          role="group"
          aria-label={t('calendar.conferencing')}
        >
          <For each={choices()}>
            {(choice) => (
              <div
                class="relative isolate flex min-w-0 items-center gap-1 rounded-[20px] px-3 py-2"
                classList={{
                  'bg-accent-bg ring-1 ring-inset ring-accent/30':
                    choice.value === value(),
                  'not-touch:hover:bg-hover': choice.value !== value(),
                }}
              >
                <CalendarCallRow
                  mobile
                  mode="edit"
                  choice={choice.value}
                  title={
                    choice.value === 'existing'
                      ? label(choice.value)
                      : choice.label
                  }
                  detail={detail(choice.value)}
                  url={link(choice.value)}
                  placeholder={choice.value !== 'none' && !link(choice.value)}
                  buttonProps={{
                    type: 'button',
                    class:
                      "flex min-w-0 flex-1 text-left before:absolute before:-z-10 before:inset-0 before:content-[''] keyboard:focus-visible:ring-2 keyboard:focus-visible:ring-edge-muted",
                    'aria-pressed': choice.value === value(),
                    disabled: disabled(),
                    onClick: () => {
                      conference.choose(choice.value);
                      conference.close();
                      menus.close();
                    },
                  }}
                />
              </div>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
