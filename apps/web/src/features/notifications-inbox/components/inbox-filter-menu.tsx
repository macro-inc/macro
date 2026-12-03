import { t } from '@app/lib/i18n';
import FilterIcon from '@icon/system/regular/funnel-simple.svg';
import { CountBadge, Dropdown } from '@ui';
import { For } from 'solid-js';
import type { InboxCategory } from '../core/inbox-filters';
import { INBOX_FILTER_GROUPS } from './inbox-filter-groups';

export type InboxFilterProps = {
  isSelected: (category: InboxCategory) => boolean;
  isOnly: (category: InboxCategory) => boolean;
  activeCount: number;
  hasTypeFilter: boolean;
  onSelectedChange: (category: InboxCategory, selected: boolean) => void;
  onOnly: (category: InboxCategory) => void;
  onNone: () => void;
  onReset: () => void;
};

/** Checkmarks describe the visible kinds; Only and All replace the selection. */
export function InboxFilterMenu(
  props: InboxFilterProps & {
    open: boolean;
    onOpenChange: (open: boolean) => void;
  }
) {
  return (
    <Dropdown
      placement="bottom-end"
      open={props.open}
      onOpenChange={props.onOpenChange}
    >
      <Dropdown.Trigger
        variant="ghost"
        size={props.activeCount ? 'xs' : 'icon-xs'}
        aria-label={t('notificationsInbox.filter')}
        tooltip={t('notificationsInbox.filter')}
      >
        <FilterIcon class="size-4 shrink-0" />
        <CountBadge count={props.activeCount} />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-64 max-w-80">
        <div class="flex items-center justify-between gap-2 px-1">
          <Dropdown.Item
            class="w-auto"
            closeOnSelect={false}
            onSelect={props.onReset}
          >
            {t('notificationsInbox.selectAll')}
          </Dropdown.Item>
          <Dropdown.Item
            class="w-auto"
            closeOnSelect={false}
            onSelect={props.onNone}
          >
            {t('notificationsInbox.selectNone')}
          </Dropdown.Item>
        </div>
        <Dropdown.Separator class="my-1 border-t border-edge-divider" />
        <Dropdown.Group>
          <Dropdown.GroupLabel>
            {t('notificationsInbox.type')}
          </Dropdown.GroupLabel>
          <For each={INBOX_FILTER_GROUPS[0].options}>
            {(option) => (
              <Dropdown.MultiSelectItem
                label={option.label}
                checked={props.isSelected(option.id)}
                onChange={(checked) =>
                  props.onSelectedChange(option.id, checked)
                }
                onOnly={() => props.onOnly(option.id)}
                onlyLabel={
                  props.isOnly(option.id)
                    ? t('notificationsInbox.statusAll')
                    : t('notificationsInbox.only')
                }
                onlyAriaLabel={
                  props.isOnly(option.id)
                    ? t('notificationsInbox.selectAll')
                    : t('notificationsInbox.selectOnly', {
                        category: option.label,
                      })
                }
              >
                {option.icon?.()}
                <span class="min-w-0 truncate">{option.label}</span>
              </Dropdown.MultiSelectItem>
            )}
          </For>
        </Dropdown.Group>
        <Dropdown.Separator class="my-1 border-t border-edge-divider" />
        <Dropdown.Item
          closeOnSelect={false}
          disabled={!props.hasTypeFilter}
          onSelect={props.onReset}
        >
          {t('notificationsInbox.resetFilters')}
        </Dropdown.Item>
      </Dropdown.Content>
    </Dropdown>
  );
}
