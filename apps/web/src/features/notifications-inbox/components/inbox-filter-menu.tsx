import { ListFilterClearItem } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { isModality } from '@core/mobile/inputModality';
import FilterIcon from '@icon/system/regular/funnel-simple.svg';
import { Button, CountBadge, Dropdown } from '@ui';
import { For, onCleanup } from 'solid-js';
import type { InboxCategory } from '../core/inbox-filters';
import { INBOX_FILTER_GROUPS } from './inbox-filter-groups';

export type InboxFilterProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  isSelected: (category: InboxCategory) => boolean;
  isOnly: (category: InboxCategory) => boolean;
  activeCount: number;
  hasTypeFilter: boolean;
  onSelectedChange: (category: InboxCategory, selected: boolean) => void;
  onOnly: (category: InboxCategory) => void;
  onNone: () => void;
  onReset: () => void;
};

/**
 * Kobalte menus swallow Tab and move focus to their last tabbable control, so
 * the Select all and None buttons would be unreachable from the keyboard. This
 * takes Tab first, in the capture phase, and walks a cycle of three stops: the
 * menu's rows (arrow keys move within them), Select all, and None. Shift+Tab
 * walks it backwards. Returning to the rows refocuses the row that had focus.
 */
function cycleTabStops(
  content: HTMLElement,
  buttons: () => HTMLButtonElement[]
) {
  let lastRow: HTMLElement | undefined;

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Tab') return;

    const stops = buttons();
    const active = document.activeElement;
    const buttonIndex =
      active instanceof HTMLButtonElement ? stops.indexOf(active) : -1;
    if (buttonIndex === -1 && active instanceof HTMLElement) {
      lastRow = active;
    }

    // The rows are stop 0; the buttons follow in order.
    const current = buttonIndex + 1;
    const step = event.shiftKey ? -1 : 1;
    const next = (current + step + stops.length + 1) % (stops.length + 1);

    event.preventDefault();
    event.stopPropagation();
    if (next > 0) {
      stops[next - 1]?.focus();
      return;
    }

    const row =
      lastRow?.isConnected && lastRow !== content
        ? lastRow
        : content.querySelector<HTMLElement>('[role="menuitemcheckbox"]');
    row?.focus();
  };

  content.addEventListener('keydown', onKeyDown, true);
  onCleanup(() => content.removeEventListener('keydown', onKeyDown, true));
}

/**
 * Checkmarks describe the visible kinds; Only and All replace the selection.
 * Each section is a `Dropdown.Group`: the menu draws the dividers between them.
 */
export function InboxFilterMenu(props: InboxFilterProps) {
  let selectAllButton: HTMLButtonElement | undefined;
  let noneButton: HTMLButtonElement | undefined;
  const headerButtons = () =>
    [selectAllButton, noneButton].filter((button) => button !== undefined);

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
      <Dropdown.Content
        class="min-w-64 max-w-80"
        ref={(content: HTMLElement) => cycleTabStops(content, headerButtons)}
        onOpenAutoFocus={(event) => {
          // Kobalte would focus Select all, the first tabbable control, and
          // leave its own highlight on the first row. Open on that row.
          event.preventDefault();
          if (isModality('touch')) return;
          if (!(event.currentTarget instanceof HTMLElement)) return;
          event.currentTarget
            .querySelector<HTMLElement>('[role="menuitemcheckbox"]')
            ?.focus({ preventScroll: true });
        }}
      >
        <Dropdown.Group class="flex-row items-center justify-between gap-2">
          <Button
            ref={selectAllButton}
            variant="ghost"
            size="sm"
            onClick={props.onReset}
          >
            {t('notificationsInbox.selectAll')}
          </Button>
          <Button
            ref={noneButton}
            variant="ghost"
            size="sm"
            onClick={props.onNone}
          >
            {t('notificationsInbox.selectNone')}
          </Button>
        </Dropdown.Group>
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
        <ListFilterClearItem
          closeOnSelect={false}
          disabled={!props.hasTypeFilter}
          onSelect={props.onReset}
        />
      </Dropdown.Content>
    </Dropdown>
  );
}
