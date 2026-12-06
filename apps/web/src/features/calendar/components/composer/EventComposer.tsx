import { t } from '@app/lib/i18n';
import BellIcon from '@icon/system/regular/bell-simple.svg';
import CalendarIcon from '@icon/system/regular/calendar-blank.svg';
import ClockIcon from '@icon/system/regular/clock.svg';
import EyeIcon from '@icon/system/regular/eye.svg';
import LocationIcon from '@icon/system/regular/map-pin.svg';
import DescriptionIcon from '@icon/system/regular/text-align-left.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import BriefcaseIcon from '@macro-inc/entity-icons/svg/briefcase.svg';
import { type ComponentProps, createSignal, type JSX, Show } from 'solid-js';
import { useCalendarComposer } from '../../context/calendar-composer-context';
import { focusFirstControl } from '../../utils/composer-focus';
import { CalendarComposerIdentity } from './desktop/CalendarComposerIdentity';
import { ComposerBusy } from './desktop/ComposerBusy';
import { ComposerReminderSelect } from './desktop/ComposerReminderSelect';
import { DesktopComposerFooter } from './desktop/DesktopComposerFooter';
import { ComposerCalendar } from './parts/ComposerCalendar';
import { ComposerConference } from './parts/ComposerConference';
import type { ComposerDescription } from './parts/ComposerDescription';
import { ComposerKind } from './parts/ComposerKind';
import { ComposerNotices } from './parts/ComposerNotices';
import { ComposerRoot } from './parts/ComposerRoot';
import { ComposerTitle } from './parts/ComposerTitle';
import { ComposerVisibility } from './parts/ComposerVisibility';
import { ComposerCalendarSummary } from './rows/ComposerCalendarSummary';
import { ComposerDateGroup } from './rows/ComposerDateGroup';
import { ComposerGuestsGroup } from './rows/ComposerGuestsGroup';
import { ComposerRow } from './rows/ComposerRow';
import { ComposerSummary } from './rows/ComposerSummary';
import { ComposerTextRow } from './rows/ComposerTextRow';
import { useComposerSummaryText } from './rows/composer-summary-text';

/**
 * Every part owns its resting and open rendering and reads the draft from
 * the composer context, so one part works on its own under `Root`.
 * `defaultOpen` starts a part open (a group shows its controls, a text row
 * its editor) without moving focus.
 */
type PartProps = { defaultOpen?: boolean };

/** A group opened by a press: open, then hand the keyboard to it. */
function createGroupOpen(defaultOpen: boolean | undefined) {
  const [open, setOpen] = createSignal(defaultOpen ?? false);
  let region: HTMLElement | undefined;
  return {
    open,
    regionRef: (element: HTMLElement) => {
      region = element;
    },
    openByPress: (focus = true) => {
      setOpen(true);
      if (focus)
        queueMicrotask(() => {
          if (region?.isConnected) focusFirstControl(region);
        });
    },
  };
}

function Title(props: { autofocus?: boolean }) {
  // A saved event names its calendar in the icon column beside the title.
  return (
    <ComposerRow heading inset icon={<CalendarComposerIdentity />}>
      <ComposerTitle autofocus={props.autofocus} />
    </ComposerRow>
  );
}

/** A new event's kind choices; a saved event's kind can't change, so none. */
function Kind() {
  const model = useCalendarComposer();
  return (
    <Show when={!model.isEdit()}>
      <ComposerRow inset class="pt-1">
        <ComposerKind f3 />
      </ComposerRow>
    </Show>
  );
}

function When(props: PartProps & { pinned?: boolean }) {
  const model = useCalendarComposer();
  const group = createGroupOpen(props.defaultOpen);
  const { dateTitle, dateDetail } = useComposerSummaryText();
  return (
    <ComposerRow icon={<ClockIcon class="size-4.5" />}>
      <Show
        when={group.open()}
        fallback={
          <ComposerSummary
            name="date"
            disabled={
              model.fieldIsDisabled('start') && model.fieldIsDisabled('end')
            }
            title={dateTitle()}
            detail={dateDetail()}
            onOpen={() => group.openByPress()}
          />
        }
      >
        <div ref={group.regionRef}>
          <ComposerDateGroup pinned={props.pinned} />
        </div>
      </Show>
    </ComposerRow>
  );
}

/**
 * Opened by a press, the guest picker opens with the group; started open,
 * the group waits for a press on its search field. Closing the picker with
 * no one invited returns to "Add guests", and the next press opens it again.
 */
function Guests(props: PartProps) {
  const model = useCalendarComposer();
  // How the group last opened: started open, or by a press on the summary.
  const [open, setOpen] = createSignal<'started' | 'pressed' | undefined>(
    props.defaultOpen ? 'started' : undefined
  );
  let summary: HTMLButtonElement | undefined;
  const rest = (restoreFocus: boolean) => {
    setOpen(undefined);
    if (restoreFocus)
      queueMicrotask(() => summary?.focus({ preventScroll: true }));
  };
  const { guestDetail } = useComposerSummaryText();
  const count = () => model.guests.selected.length;
  return (
    <ComposerRow icon={<UsersIcon class="size-4.5" />}>
      <Show
        when={open()}
        fallback={
          <ComposerSummary
            ref={(element) => (summary = element)}
            name="guests"
            disabled={model.formIsDisabled()}
            title={
              count()
                ? t('calendar.guestCount', { count: count() })
                : t('calendar.guestSummaryEmpty')
            }
            detail={count() ? guestDetail() : undefined}
            empty={count() === 0}
            onOpen={() => setOpen('pressed')}
          />
        }
      >
        <ComposerGuestsGroup
          pickerOpen={open() === 'pressed'}
          onEmptyClose={rest}
        />
      </Show>
    </ComposerRow>
  );
}

/**
 * The call row; open, its choices menu shows. With no call to add it shows
 * only the event's own, read-only, or nothing.
 */
function Call(props: PartProps) {
  const model = useCalendarComposer();
  return (
    <Show when={model.showsConference()}>
      <ComposerConference
        provider={model.capabilities()?.conferenceProvider}
        macroEnabled={model.macroCallsEnabled()}
        value={model.state().conference}
        hasChoice={model.controller.conferenceHasChoice()}
        original={model.controller.initialConferenceChoice()}
        keepOrRemoveOnly={model.conferenceLocked()}
        existing={model.existingConference()}
        wide
        defaultOpen={props.defaultOpen}
        readOnly={!model.conferenceEditable()}
        onChange={(value) => model.controller.setField('conference', value)}
        disabled={model.fieldIsDisabled('conference')}
      />
    </Show>
  );
}

function Location(props: PartProps) {
  return (
    <ComposerRow icon={<LocationIcon class="size-4.5" />}>
      <ComposerTextRow field="location" defaultOpen={props.defaultOpen} />
    </ComposerRow>
  );
}

function Description(
  props: PartProps & {
    resolveAppLink?: ComponentProps<
      typeof ComposerDescription
    >['resolveAppLink'];
  }
) {
  return (
    <ComposerRow icon={<DescriptionIcon class="size-4.5" />}>
      <ComposerTextRow
        field="description"
        defaultOpen={props.defaultOpen}
        resolveAppLink={props.resolveAppLink}
      />
    </ComposerRow>
  );
}

/** Reminders, show-as and visibility, in that order, one row each. */
function CalendarSettingRows() {
  return (
    <>
      <ComposerRow icon={<BellIcon class="size-4.5" />}>
        <ComposerReminderSelect />
      </ComposerRow>
      <ComposerRow icon={<BriefcaseIcon class="size-4.5" />}>
        <ComposerBusy />
      </ComposerRow>
      <ComposerRow icon={<EyeIcon class="size-4.5" />}>
        <ComposerVisibility />
      </ComposerRow>
    </>
  );
}

/**
 * A new event's calendar and its settings: one summary, open as rows. A
 * saved event's calendar sits by its title, so its settings always show.
 */
function Calendar(props: PartProps) {
  const model = useCalendarComposer();
  const group = createGroupOpen(props.defaultOpen);
  return (
    <Show
      when={!model.isEdit()}
      fallback={
        <div class="flex flex-col gap-2">
          <CalendarSettingRows />
        </div>
      }
    >
      <Show
        when={group.open()}
        fallback={
          <ComposerCalendarSummary
            disabled={model.formIsDisabled()}
            onOpen={() => group.openByPress()}
          />
        }
      >
        <div class="flex flex-col gap-2" ref={group.regionRef}>
          <Show when={model.showsCalendarChoice()}>
            <ComposerRow icon={<CalendarIcon class="size-4.5" />}>
              <ComposerCalendar />
            </ComposerRow>
          </Show>
          <CalendarSettingRows />
        </div>
      </Show>
    </Show>
  );
}

/** Why fields are read-only or locked, when they are. */
function Notices() {
  return <ComposerNotices />;
}

/** A save error above Cancel and Save. */
function Footer(props: {
  onCancel: () => void;
  saveError?: string;
  leading?: JSX.Element;
}) {
  return (
    <div class="flex flex-col">
      <Show when={props.saveError}>
        {(error) => (
          <p role="alert" class="px-6 text-sm text-failure">
            {error()}
          </p>
        )}
      </Show>
      <DesktopComposerFooter
        f3
        onCancel={props.onCancel}
        leading={props.leading}
      />
    </div>
  );
}

export const EventComposer = {
  Root: ComposerRoot,
  Title,
  Kind,
  When,
  Guests,
  Call,
  Location,
  Description,
  Calendar,
  Notices,
  Footer,
};
