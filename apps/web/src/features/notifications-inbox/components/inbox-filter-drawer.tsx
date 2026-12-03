import { MobileFilterDrawer } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { Button } from '@ui';
import { For } from 'solid-js';
import { INBOX_FILTER_GROUPS } from './inbox-filter-groups';
import type { InboxFilterProps } from './inbox-filter-menu';

/** Touch has the same actions as the menu, with permanently visible shortcuts. */
export function InboxFilterDrawer(props: InboxFilterProps) {
  return (
    <MobileFilterDrawer
      open={props.open}
      onOpenChange={props.onOpenChange}
      triggerLabel={t('notificationsInbox.filter')}
      label={t('notificationsInbox.filters')}
      activeCount={props.activeCount}
      hasActiveFilters={props.hasTypeFilter}
      onClear={props.onReset}
      clearLabel={t('notificationsInbox.resetFilters')}
      footerEnd={() => (
        <Button
          variant="primary"
          size="sm"
          onClick={() => props.onOpenChange(false)}
        >
          {t('notificationsInbox.showNotifications')}
        </Button>
      )}
    >
      <div class="mx-6 mb-2 flex items-center justify-between gap-2 border-b border-edge-divider pb-2">
        <Button variant="ghost" size="sm" onClick={props.onReset}>
          {t('notificationsInbox.selectAll')}
        </Button>
        <Button variant="ghost" size="sm" onClick={props.onNone}>
          {t('notificationsInbox.selectNone')}
        </Button>
      </div>
      <div class="px-3" role="group" aria-label={t('notificationsInbox.type')}>
        <For each={INBOX_FILTER_GROUPS[0].options}>
          {(option) => (
            <div class="flex items-center gap-1">
              <MobileFilterDrawer.Option
                class="min-w-0 flex-1"
                checked={props.isSelected(option.id)}
                onChange={(checked) =>
                  props.onSelectedChange(option.id, checked)
                }
                icon={option.icon?.()}
              >
                {option.label}
              </MobileFilterDrawer.Option>
              <Button
                variant="ghost"
                size="sm"
                aria-label={
                  props.isOnly(option.id)
                    ? t('notificationsInbox.selectAll')
                    : t('notificationsInbox.selectOnly', {
                        category: option.label,
                      })
                }
                onClick={() => props.onOnly(option.id)}
              >
                {props.isOnly(option.id)
                  ? t('notificationsInbox.statusAll')
                  : t('notificationsInbox.only')}
              </Button>
            </div>
          )}
        </For>
      </div>
    </MobileFilterDrawer>
  );
}
