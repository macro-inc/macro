import { t } from '@app/lib/i18n';
import CalendarDotsIcon from '@icon/system/regular/calendar-dots.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import MapPinIcon from '@icon/system/regular/map-pin.svg';
import RepeatIcon from '@icon/system/regular/repeat.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { Popover } from '@kobalte/core/popover';
import { useProperty } from '@property/core/context';
import { Root as PropertyRoot } from '@property/core/Root';
import { EditorPopover } from '@property/editors/popover/EditorPopover';
import { PropertyCaret } from '@property/extractors/PropertyCaret';
import { PropertyPill } from '@property/extractors/PropertyPill';
import type { EntityProperty } from '@property/types';
import { cn, MenuLayer, Select, SelectFieldTrigger, Tooltip } from '@ui';
import { type Accessor, createSignal, For, Show } from 'solid-js';
import { EventComposerPopoverPortal } from './EventComposerPopoverPortal';
import {
  AddOnlyGuestsEditor,
  EventGuestPicker,
  EventGuestRow,
  guestDisplayName,
} from './EventGuestsEditor';
import {
  type EventEditorCalendarOption,
  type EventEditorGuestOption,
  guestEmail,
  type SelectedEventEditorGuest,
} from './event-form-model';

// A disabled pill dims, as the date and time pills do, and takes no pointer,
// so it shows no hover; a tooltip around it still explains why.
const PROPERTY_TRIGGER_CLASS =
  'group flex h-7 items-center justify-between gap-1.5 rounded-full border border-edge-muted bg-control px-2 py-1 text-left text-xs leading-tight text-ink-muted hover:bg-hover hover:text-ink focus-visible:bg-active focus-visible:text-ink focus-visible:ring-accent/10 data-expanded:bg-hover data-expanded:text-ink disabled:pointer-events-none disabled:opacity-50';
const PROPERTY_VALUE_CLASS =
  'group-hover:text-ink group-focus-visible:text-ink group-data-expanded:text-ink';

export type EventComposerSelectOption = {
  value: string;
  label: string;
};

const GUESTS_PROPERTY_ID = 'event-composer-guests';

function guestsAsProperty(
  selected: SelectedEventEditorGuest[]
): EntityProperty {
  return {
    propertyId: GUESTS_PROPERTY_ID,
    propertyDefinitionId: GUESTS_PROPERTY_ID,
    displayName: t('calendar.guests'),
    isMultiSelect: true,
    owner: { scope: 'system' },
    specificEntityType: 'USER',
    createdAt: new Date(0),
    updatedAt: new Date(0),
    valueType: 'ENTITY',
    value: selected.map((guest) => ({
      entity_id: guest.id,
      entity_type: 'USER',
    })),
  };
}

export interface EventComposerGuestsPillProps {
  options: Accessor<EventEditorGuestOption[]>;
  selected: SelectedEventEditorGuest[];
  onChange: (selected: SelectedEventEditorGuest[]) => void;
  disabled?: boolean;
  readOnly?: boolean;
  /** Why a read-only guest list cannot change, shown as a tooltip. */
  readOnlyReason?: string;
  /**
   * The organizer hides the guest list, so `selected` holds only the guests
   * the viewer may see and the pill names the list hidden instead.
   */
  guestListHidden?: boolean;
  /**
   * The event's current guests when the viewer may add guests but not remove
   * them; they stay in `selected` and the editor only adds to them.
   */
  currentGuests?: SelectedEventEditorGuest[];
  hideIcon?: boolean;
}

function guestPropertyLabel(selected: SelectedEventEditorGuest[]) {
  if (selected.length === 0) return t('calendar.guests');
  if (selected.length > 1)
    return t('calendar.guestCount', { count: selected.length });
  return guestDisplayName(selected[0]);
}

function ReadOnlyEventComposerGuestsPill(props: EventComposerGuestsPillProps) {
  const [open, setOpen] = createSignal(false);

  return (
    <Popover
      open={open() && !props.disabled}
      onOpenChange={setOpen}
      placement="bottom-start"
      gutter={4}
      flip
      slide
    >
      <Tooltip
        label={props.readOnlyReason ?? ''}
        disabled={!props.readOnlyReason || open()}
      >
        <Popover.Trigger
          disabled={props.disabled}
          aria-label={
            props.guestListHidden
              ? t('calendar.guestListHidden')
              : t('calendar.guests')
          }
          aria-readonly="true"
          aria-description={props.readOnlyReason}
          class={cn(PROPERTY_TRIGGER_CLASS, 'max-w-48 overflow-hidden')}
        >
          <Show when={!props.hideIcon}>
            <UsersIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
          </Show>
          <span
            class={cn(
              'min-w-0 truncate',
              PROPERTY_VALUE_CLASS,
              props.selected.length > 0
                ? 'text-current'
                : 'text-ink-extra-muted'
            )}
          >
            {props.guestListHidden
              ? t('calendar.guestListHidden')
              : guestPropertyLabel(props.selected)}
          </span>
          <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
        </Popover.Trigger>
      </Tooltip>
      <EventComposerPopoverPortal>
        <MenuLayer>
          <Popover.Content class="menu-surface z-action-menu w-72 max-w-[calc(100vw-1rem)] p-1.5 text-sm menu-open-animation">
            <Popover.Title class="sr-only">
              {t('calendar.guests')}
            </Popover.Title>
            <Show when={props.readOnlyReason}>
              {(reason) => (
                <p class="px-2 pt-1 pb-2 text-xs text-ink-muted">{reason()}</p>
              )}
            </Show>
            <Show
              when={props.selected.length > 0}
              fallback={
                <Show when={!props.guestListHidden}>
                  <p class="px-2 py-4 text-center text-sm text-ink-muted">
                    {t('calendar.noGuests')}
                  </p>
                </Show>
              }
            >
              <div class="flex max-h-64 flex-col overflow-y-auto">
                <For each={props.selected}>
                  {(guest) => <EventGuestRow guest={guest} />}
                </For>
              </div>
            </Show>
          </Popover.Content>
        </MenuLayer>
      </EventComposerPopoverPortal>
    </Popover>
  );
}

function EditableEventComposerGuestsPill(props: EventComposerGuestsPillProps) {
  return (
    <PropertyRoot
      property={guestsAsProperty(props.selected)}
      canEdit={!props.disabled}
    >
      <GuestsPillTrigger {...props} />
      <GuestsPopoverEditor
        selected={props.selected}
        currentGuests={props.currentGuests}
        options={props.options}
        onChange={props.onChange}
      />
    </PropertyRoot>
  );
}

function GuestsPillTrigger(props: EventComposerGuestsPillProps) {
  const ctx = useProperty();
  return (
    <PropertyPill
      aria-label={t('calendar.guests')}
      aria-expanded={ctx.editorOpen()}
      data-expanded={ctx.editorOpen() ? '' : undefined}
      class={cn(PROPERTY_TRIGGER_CLASS, 'max-w-48 overflow-hidden')}
    >
      <Show when={!props.hideIcon}>
        <UsersIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
      </Show>
      <span
        class={cn(
          'min-w-0 truncate',
          PROPERTY_VALUE_CLASS,
          props.selected.length > 0 ? 'text-current' : 'text-ink-extra-muted'
        )}
      >
        {guestPropertyLabel(props.selected)}
      </span>
      <PropertyCaret class="text-ink-extra-muted" />
    </PropertyPill>
  );
}

function GuestsPopoverEditor(props: {
  selected: SelectedEventEditorGuest[];
  currentGuests?: SelectedEventEditorGuest[];
  options: Accessor<EventEditorGuestOption[]>;
  onChange: (selected: SelectedEventEditorGuest[]) => void;
}) {
  const ctx = useProperty();
  return (
    <Show when={ctx.editorOpen()}>
      <EditorPopover portalScope="local">
        <GuestsEditor {...props} onClose={() => ctx.closeEditor()} />
      </EditorPopover>
    </Show>
  );
}

/** The add-only editor, or the picker, for guests chosen so far. */
function GuestsEditor(props: {
  selected: SelectedEventEditorGuest[];
  currentGuests?: SelectedEventEditorGuest[];
  options: Accessor<EventEditorGuestOption[]>;
  onChange: (selected: SelectedEventEditorGuest[]) => void;
  onClose: () => void;
  /** Fill a sized container, such as a sheet, rather than a popover's height. */
  fillHeight?: boolean;
}) {
  return (
    <Show
      when={props.currentGuests}
      fallback={
        <EventGuestPicker
          options={props.options}
          selected={props.selected}
          onChange={props.onChange}
          onClose={props.onClose}
          fillHeight={props.fillHeight}
        />
      }
    >
      {(currentGuests) => {
        const isCurrent = (guest: SelectedEventEditorGuest) =>
          currentGuests().some(
            (current) =>
              guestEmail(current).toLowerCase() ===
              guestEmail(guest).toLowerCase()
          );
        return (
          <AddOnlyGuestsEditor
            options={props.options}
            current={currentGuests()}
            added={props.selected.filter((guest) => !isCurrent(guest))}
            onAddedChange={(added) =>
              props.onChange([...currentGuests(), ...added])
            }
            onClose={props.onClose}
          />
        );
      }}
    </Show>
  );
}

/** Compact guest property pill with editable and read-only dropdown views. */
export function EventComposerGuestsPill(props: EventComposerGuestsPillProps) {
  return (
    <Show
      when={props.readOnly}
      fallback={<EditableEventComposerGuestsPill {...props} />}
    >
      <ReadOnlyEventComposerGuestsPill {...props} />
    </Show>
  );
}

export interface EventComposerLocationPillProps {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  hideIcon?: boolean;
}

/** Compact editable location property pill. */
export function EventComposerLocationPill(
  props: EventComposerLocationPillProps
) {
  const [open, setOpen] = createSignal(false);
  let input: HTMLInputElement | undefined;

  return (
    <Popover
      open={open() && !props.disabled}
      onOpenChange={(nextOpen) => setOpen(!props.disabled && nextOpen)}
      placement="bottom-start"
      gutter={4}
      flip
      slide
    >
      <Popover.Trigger
        disabled={props.disabled}
        aria-label={t('calendar.location')}
        class={cn(PROPERTY_TRIGGER_CLASS, 'max-w-48 overflow-hidden')}
      >
        <Show when={!props.hideIcon}>
          <MapPinIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
        </Show>
        <span
          class={cn(
            'min-w-0 truncate',
            PROPERTY_VALUE_CLASS,
            props.value ? 'text-current' : 'text-ink-extra-muted'
          )}
        >
          {props.value || t('calendar.addLocation')}
        </span>
        <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
      </Popover.Trigger>
      <EventComposerPopoverPortal>
        <MenuLayer>
          <Popover.Content
            class="menu-surface z-action-menu w-72 max-w-[calc(100vw-1rem)] p-2 menu-open-animation"
            onOpenAutoFocus={(event) => {
              event.preventDefault();
              queueMicrotask(() => input?.focus());
            }}
          >
            <Popover.Title class="sr-only">
              {t('calendar.location')}
            </Popover.Title>
            <input
              ref={input}
              type="text"
              value={props.value}
              onInput={(event) => props.onChange(event.currentTarget.value)}
              placeholder={t('calendar.addLocation')}
              aria-label={t('calendar.location')}
              disabled={props.disabled}
              class="h-8 w-full rounded-md border border-edge-muted bg-control px-2 text-sm text-ink outline-none placeholder:text-ink-placeholder focus:border-accent"
            />
          </Popover.Content>
        </MenuLayer>
      </EventComposerPopoverPortal>
    </Popover>
  );
}

export interface EventComposerRecurrencePillProps {
  options: EventComposerSelectOption[];
  value: EventComposerSelectOption;
  onChange: (value: string) => void;
  disabled?: boolean;
  readOnly?: boolean;
  /** Why a read-only rule cannot change, shown as a tooltip. */
  readOnlyReason?: string;
  /** Id of the line that explains the pill, such as its read-only reason. */
  describedBy?: string;
  hideIcon?: boolean;
}

/** Compact recurrence property pill. */
export function EventComposerRecurrencePill(
  props: EventComposerRecurrencePillProps
) {
  return (
    <Select<EventComposerSelectOption>
      options={props.options}
      value={props.value}
      onChange={(option) => {
        if (option && !props.readOnly) props.onChange(option.value);
      }}
      optionValue="value"
      optionTextValue="label"
      optionDisabled={() => props.readOnly === true}
      disabled={props.disabled}
    >
      {/* Always wrapped, so the reason coming and going never moves the
          trigger to a new parent. */}
      <Tooltip
        label={props.readOnlyReason ?? ''}
        disabled={!props.readOnlyReason}
      >
        <Select.Trigger
          as={SelectFieldTrigger}
          aria-label={t('calendar.composerRepeats')}
          aria-readonly={props.readOnly || undefined}
          aria-describedby={props.describedBy}
          class={cn(PROPERTY_TRIGGER_CLASS, 'max-w-48')}
        >
          <Show when={!props.hideIcon}>
            <RepeatIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
          </Show>
          <Select.Value<EventComposerSelectOption>>
            {(selectState) => selectState.selectedOption().label}
          </Select.Value>
          <Select.Icon />
        </Select.Trigger>
      </Tooltip>
      <Select.Content portalScope="local">
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}

export interface EventComposerCalendarPillProps {
  options: EventEditorCalendarOption[];
  value: EventEditorCalendarOption | undefined;
  onChange: (calendarId: string) => void;
  disabled?: boolean;
  readOnly?: boolean;
}

/** Compact calendar property pill. */
export function EventComposerCalendarPill(
  props: EventComposerCalendarPillProps
) {
  return (
    <Select<EventEditorCalendarOption>
      placeholder={t('calendar.chooseCalendar')}
      options={props.options}
      value={props.value}
      onChange={(option) => {
        if (option && !props.readOnly) props.onChange(option.id);
      }}
      optionValue="id"
      optionTextValue="label"
      optionDisabled={() => props.readOnly === true}
      disabled={props.disabled}
    >
      <Select.Trigger
        as={SelectFieldTrigger}
        aria-label={t('calendar.composerCalendar')}
        aria-readonly={props.readOnly || undefined}
        class={cn(PROPERTY_TRIGGER_CLASS, 'w-40')}
      >
        <CalendarDotsIcon class="size-3.5 shrink-0 text-ink-extra-muted" />
        <Select.Value<EventEditorCalendarOption>>
          {(selectState) => selectState.selectedOption().label}
        </Select.Value>
        <Select.Icon />
      </Select.Trigger>
      <Select.Content portalScope="local">
        <Select.Listbox />
      </Select.Content>
    </Select>
  );
}
