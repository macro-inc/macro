import { t } from '@app/lib/i18n';
import { beginInteraction, usePending } from '@app/observability/flow';
import { UserIcon } from '@core/component/UserIcon';
import { emailToId, type IUser } from '@core/user';
import CheckIcon from '@icon/system/regular/check.svg';
import { useQuickAccessEntities } from '@property/editors/selectors/entityUtils';
import { useTeamAvailabilityQuery } from '@queries/calendar/team-availability';
import { Button, Input } from '@ui';
import * as EmailValidator from 'email-validator';
import {
  type Accessor,
  createMemo,
  createSignal,
  For,
  onMount,
  Show,
} from 'solid-js';
import { useCalendarComposer } from '../../../context/calendar-composer-context';
import {
  composerGuestKey,
  composerGuestUser,
  orderedComposerGuests,
} from '../../../core/composer-guests';
import { composerAvailabilityRange } from '../../../primitives/composer-availability-range';
import { createComposerGuestSelection } from '../../../primitives/create-composer-guest-selection';
import { BusyIndicator } from '../../BusyIndicator';
import {
  type EventEditorGuestOption,
  initialGuestOptions,
  type SelectedEventEditorGuest,
} from '../event-form-model';

export interface ComposerGuestPickerProps {
  options: Accessor<EventEditorGuestOption[]>;
  selected: SelectedEventEditorGuest[];
  excluded?: SelectedEventEditorGuest[];
  organizerEmail?: string;
  onChange: (selected: SelectedEventEditorGuest[]) => void;
  onClose: () => void;
  fillHeight?: boolean;
}

export function ComposerGuestPicker(props: ComposerGuestPickerProps) {
  const model = useCalendarComposer();
  const [search, setSearch] = createSignal('');
  let input: HTMLInputElement | undefined;
  onMount(() => queueMicrotask(() => input?.focus({ preventScroll: true })));
  const selection = createComposerGuestSelection({
    options: props.options,
    selected: () => props.selected,
    excluded: () => props.excluded ?? [],
    organizerEmail: () => props.organizerEmail,
    onChange: props.onChange,
  });
  const source = useQuickAccessEntities(
    () => 'USER',
    search,
    () => true,
    selection.excludedIds
  );
  const selected = () => {
    const current = [...(props.excluded ?? []), ...props.selected];
    const organizer = props.organizerEmail;
    if (
      organizer &&
      !current.some(
        (guest) => guest.data.email.toLowerCase() === organizer.toLowerCase()
      )
    ) {
      current.unshift(...initialGuestOptions(organizer, props.options()));
    }
    return orderedComposerGuests(current, organizer);
  };
  const suggestions = createMemo(() => {
    const byEmail = new Map<string, IUser>();
    for (const item of source.items())
      byEmail.set(item.data.email.toLowerCase(), item.data);
    const text = search().trim().toLowerCase();
    // The contact window already matched and ranked its rows. Only local
    // event metadata needs matching; do not discard the window's fuzzy matches.
    for (const user of selection.users()) {
      const email = user.email.toLowerCase();
      if (
        !byEmail.has(email) &&
        (!text || `${user.name ?? ''} ${email}`.toLowerCase().includes(text))
      )
        byEmail.set(email, user);
    }
    const chosen = new Set(
      selected().map((guest) => guest.data.email.toLowerCase())
    );
    return [...byEmail.values()].filter(
      (user) => !chosen.has(user.email.toLowerCase())
    );
  });
  const unknownEmail = () => {
    const email = search().trim();
    if (!EmailValidator.validate(email)) return undefined;
    if (
      selected().some(
        (guest) => guest.data.email.toLowerCase() === email.toLowerCase()
      )
    )
      return undefined;
    if (
      suggestions().some(
        (user) => user.email.toLowerCase() === email.toLowerCase()
      )
    )
      return undefined;
    return email;
  };
  const availability = useTeamAvailabilityQuery(
    () => composerAvailabilityRange(model.range, model.timeZone()),
    () => [
      ...selected().map(composerGuestKey),
      ...suggestions().map((user) => user.id),
    ]
  );
  usePending('calendar.guest-availability', () => availability.isLoading);
  const busyIds = createMemo(
    () =>
      new Set(
        availability.isSuccess
          ? availability.data.members
              .filter((member) => member.busy.length > 0)
              .map((member) => member.userId)
          : []
      )
  );
  const toggle = (user: IUser, custom = false) => {
    if (
      user.email.toLowerCase() === props.organizerEmail?.toLowerCase() ||
      props.excluded?.some(
        (guest) => guest.data.email.toLowerCase() === user.email.toLowerCase()
      )
    )
      return;
    const ids = new Set(selection.selectedIds());
    if (ids.has(user.id)) ids.delete(user.id);
    else {
      selection.pick(user, custom);
      ids.add(user.id);
    }
    const interaction = beginInteraction('calendar.composer.guests.select');
    try {
      selection.commit(ids);
    } finally {
      interaction.end();
    }
    setSearch('');
    input?.focus({ preventScroll: true });
  };
  const addEmails = (text: string) => {
    const parsed = initialGuestOptions(text, props.options()).filter((guest) =>
      EmailValidator.validate(guest.data.email)
    );
    if (!parsed.length) return false;
    const ids = new Set(selection.selectedIds());
    for (const guest of parsed) {
      if (
        guest.data.email.toLowerCase() !== props.organizerEmail?.toLowerCase()
      )
        ids.add(composerGuestKey(guest));
    }
    const interaction = beginInteraction('calendar.composer.guests.select');
    try {
      selection.commit(ids);
    } finally {
      interaction.end();
    }
    setSearch('');
    return true;
  };
  return (
    <div class="calendar-composer-inputs flex min-h-0 flex-col">
      <Input
        variant="bare"
        size="md"
        ref={input}
        type="text"
        class="w-full rounded-lg bg-ink/6 px-3 py-2 text-sm outline-none"
        aria-label={t('calendar.addGuests')}
        placeholder={t('calendar.addGuests')}
        value={search()}
        onInput={(event) => setSearch(event.currentTarget.value)}
        onPaste={(event) => {
          const text = event.clipboardData?.getData('text') ?? '';
          if (!/[,;\s]/.test(text.trim())) return;
          if (addEmails(text)) event.preventDefault();
        }}
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            event.preventDefault();
            event.stopPropagation();
            props.onClose();
          } else if (event.key === ',' || event.key === 'Enter') {
            event.preventDefault();
            event.stopPropagation();
            const email = unknownEmail();
            if (email) {
              event.preventDefault();
              event.stopPropagation();
              toggle({ id: emailToId(email), email, name: email }, true);
            } else if (
              suggestions()[0] &&
              EmailValidator.validate(search().trim())
            ) {
              event.preventDefault();
              event.stopPropagation();
              toggle(suggestions()[0]);
            }
          }
        }}
      />
      <div class="max-h-64 overflow-y-auto py-1">
        <For each={selected()}>
          {(guest) => (
            <PickerChoice
              user={composerGuestUser(guest)}
              selected
              disabled={
                props.excluded?.some(
                  (fixed) => composerGuestKey(fixed) === composerGuestKey(guest)
                ) ||
                guest.data.email.toLowerCase() ===
                  props.organizerEmail?.toLowerCase()
              }
              busy={busyIds().has(composerGuestKey(guest))}
              onChoose={() => toggle(composerGuestUser(guest))}
            />
          )}
        </For>
        <Show when={unknownEmail()}>
          {(email) => (
            <Button
              variant="row"
              size="sheet-row"
              fullWidth
              class="justify-start px-3 text-left"
              onClick={() =>
                toggle(
                  { id: emailToId(email()), email: email(), name: email() },
                  true
                )
              }
            >
              {t('calendar.searchAddEmail', { email: email() })}
            </Button>
          )}
        </Show>
        <For each={suggestions()}>
          {(user) => (
            <PickerChoice
              user={user}
              busy={busyIds().has(user.id)}
              onChoose={() => toggle(user)}
            />
          )}
        </For>
        <Show when={source.hasMore()}>
          <Button
            variant="ghost"
            size="sheet-row"
            onClick={source.loadMore}
            disabled={source.isLoadingMore()}
          >
            {t('calendar.moreOptions')}
          </Button>
        </Show>
        <Show when={source.error()}>
          <p role="status">{t('calendar.composerOptionsUnavailable')}</p>
        </Show>
      </div>
    </div>
  );
}

function PickerChoice(props: {
  user: IUser;
  selected?: boolean;
  disabled?: boolean;
  busy?: boolean;
  onChoose: () => void;
}) {
  return (
    <Button
      variant="row"
      size="sheet-row"
      fullWidth
      class="justify-start gap-2 px-3 text-left"
      classList={{ 'bg-ink/6': props.selected }}
      aria-pressed={props.selected}
      disabled={props.disabled}
      onPointerDown={(event) => event.preventDefault()}
      onClick={props.onChoose}
    >
      <span class="size-6 shrink-0 rounded-full bg-ink/6">
        <UserIcon
          id={props.user.id}
          name={props.user.name}
          size="fill"
          class="bg-ink/6 text-ink"
          suppressClick
          showTooltip={false}
        />
      </span>
      <span class="min-w-0 flex-1 truncate">
        {props.user.name || props.user.email}
      </span>
      <BusyIndicator busy={props.busy} />
      <Show when={props.selected}>
        <CheckIcon aria-hidden="true" class="size-4 shrink-0 text-ink-muted" />
      </Show>
    </Button>
  );
}
