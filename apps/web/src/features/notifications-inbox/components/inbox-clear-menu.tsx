import { formatLocale, t } from '@app/lib/i18n';
import ChecksIcon from '@icon/system/regular/checks.svg';
import FilterIcon from '@icon/system/regular/funnel-simple.svg';
import { Dropdown } from '@ui';
import { cn } from '@ui/utils/classname';
import { For, Show } from 'solid-js';
import { match } from 'ts-pattern';
import type { InboxCategory, InboxClearChoice } from '../core/inbox-filters';
import { INBOX_FILTER_GROUPS } from './inbox-filter-groups';

export type InboxClearMenuProps = {
  /** Under Unread, a clear takes unread notifications only. */
  unreadOnly: boolean;
  disabled?: boolean;
  /** The kinds the type filter selects, the only ones a clear takes; empty when no type filter is on. */
  filteredKinds: readonly InboxCategory[];
  onClear: (choice: InboxClearChoice) => void;
};

/** The labels of the clear choices, shared by the menu and the drawer. */
export const clearTodayLabel = (props: InboxClearMenuProps) =>
  match({ unread: props.unreadOnly, filtered: props.filteredKinds.length > 0 })
    .with({ unread: false, filtered: false }, () =>
      t('notificationsInbox.clearToday')
    )
    .with({ unread: true, filtered: false }, () =>
      t('notificationsInbox.clearTodayUnread')
    )
    .with({ unread: false, filtered: true }, () =>
      t('notificationsInbox.clearTodayFiltered')
    )
    .with({ unread: true, filtered: true }, () =>
      t('notificationsInbox.clearTodayFilteredUnread')
    )
    .exhaustive();
export const clearAllLabel = (props: InboxClearMenuProps) =>
  match({ unread: props.unreadOnly, filtered: props.filteredKinds.length > 0 })
    .with({ unread: false, filtered: false }, () =>
      t('notificationsInbox.clearAll')
    )
    .with({ unread: true, filtered: false }, () =>
      t('notificationsInbox.clearAllUnread')
    )
    .with({ unread: false, filtered: true }, () =>
      t('notificationsInbox.clearAllFiltered')
    )
    .with({ unread: true, filtered: true }, () =>
      t('notificationsInbox.clearAllFilteredUnread')
    )
    .exhaustive();

/** The heading over the per-kind choices, which under Unread take unread rows only. */
export const clearByKindLabel = (props: InboxClearMenuProps) =>
  props.unreadOnly
    ? t('notificationsInbox.clearUnreadByKind')
    : t('notificationsInbox.clearByKind');

const CLEARABLE_KINDS = INBOX_FILTER_GROUPS[0].options;

/**
 * The kinds offered under Clear by kind: those the filter selects, or every
 * kind with no filter. One filtered kind is already what Clear all takes.
 */
export const clearByKindOptions = (props: InboxClearMenuProps) => {
  if (props.filteredKinds.length === 0) return CLEARABLE_KINDS;
  if (props.filteredKinds.length === 1) return [];
  return CLEARABLE_KINDS.filter(({ id }) => props.filteredKinds.includes(id));
};

/** Kinds named before the rest are counted ("Mentions, Email, and 5 more"). */
const NAMED_KINDS = 3;

/** What a filtered clear takes, in menu order: "Filtered to Mentions and Email". */
export function clearScopeText(kinds: readonly InboxCategory[]): string {
  const labels = CLEARABLE_KINDS.filter(({ id }) => kinds.includes(id)).map(
    ({ label }) => label
  );
  const named =
    labels.length > NAMED_KINDS
      ? [
          ...labels.slice(0, NAMED_KINDS - 1),
          t('notificationsInbox.clearFilteredMore', {
            count: labels.length - (NAMED_KINDS - 1),
          }),
        ]
      : labels;
  return t('notificationsInbox.clearFilteredTo', {
    kinds: new Intl.ListFormat(formatLocale(), {
      type: 'conjunction',
    }).format(named),
  });
}

/** The filter's funnel and the kinds a filtered clear takes. */
export function InboxClearScope(props: {
  kinds: readonly InboxCategory[];
  iconClass: string;
}) {
  return (
    <>
      <FilterIcon class={cn('shrink-0', props.iconClass)} />
      <span class="min-w-0">{clearScopeText(props.kinds)}</span>
    </>
  );
}

/** Clear today, clear all, or clear one kind, from the list header. */
export function InboxClearMenu(props: InboxClearMenuProps) {
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        disabled={props.disabled}
        variant="ghost"
        size="icon-xs"
        aria-label={t('notificationsInbox.clear')}
        tooltip={t('notificationsInbox.clear')}
      >
        <ChecksIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-48 max-w-72">
        <Dropdown.Group>
          <Show when={props.filteredKinds.length > 0}>
            <Dropdown.GroupLabel class="h-auto min-h-7 gap-1.5 py-1">
              <InboxClearScope
                kinds={props.filteredKinds}
                iconClass="size-3.5"
              />
            </Dropdown.GroupLabel>
          </Show>
          <Dropdown.Item onSelect={() => props.onClear({ kind: 'today' })}>
            {clearTodayLabel(props)}
          </Dropdown.Item>
          <Dropdown.Item onSelect={() => props.onClear({ kind: 'all' })}>
            {clearAllLabel(props)}
          </Dropdown.Item>
        </Dropdown.Group>
        <Show when={clearByKindOptions(props).length > 0}>
          <Dropdown.Separator class="my-1 border-t border-edge-divider" />
          <Dropdown.Group>
            <Dropdown.GroupLabel>{clearByKindLabel(props)}</Dropdown.GroupLabel>
            <For each={clearByKindOptions(props)}>
              {(option) => (
                <Dropdown.Item
                  onSelect={() =>
                    props.onClear({ kind: 'category', category: option.id })
                  }
                >
                  {option.icon?.()}
                  <span class="min-w-0 truncate">{option.label}</span>
                </Dropdown.Item>
              )}
            </For>
          </Dropdown.Group>
        </Show>
      </Dropdown.Content>
    </Dropdown>
  );
}
