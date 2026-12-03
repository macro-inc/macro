import { t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import SlidersHorizontalIcon from '@icon/system/regular/sliders-horizontal.svg';
import { Dropdown, InlineCheckbox } from '@ui';
import { Show } from 'solid-js';
import type { InboxLayout } from '../primitives/inbox-display';

export type InboxDisplayMenuProps = {
  condensed: boolean;
  onCondensedChange: (condensed: boolean) => void;
  /**
   * The list or the feed of cards, where the reader may choose; absent, the
   * menu offers no layout. Condensed is the list's, so the feed hides it.
   */
  layout?: {
    value: InboxLayout;
    onChange: (layout: InboxLayout) => void;
  };
  /** Open the settings that decide which notifications are delivered. */
  onOpenSettings: () => void;
};

function LayoutItem(props: { value: InboxLayout; label: string }) {
  return (
    <Dropdown.RadioItem value={props.value} closeOnSelect>
      <span class="min-w-0 flex-1 truncate">{props.label}</span>
      <Dropdown.ItemIndicator>
        <CheckIcon class="size-3.5 text-accent" />
      </Dropdown.ItemIndicator>
    </Dropdown.RadioItem>
  );
}

/**
 * The list's display options, in place of the settings button: the layout
 * (the list beside its preview, or the feed of cards) where it is offered,
 * one-line Condensed rows, and the way to the notification settings.
 */
export function InboxDisplayMenu(props: InboxDisplayMenuProps) {
  const isFeed = () => props.layout?.value === 'feed';
  return (
    <Dropdown placement="bottom-end">
      <Dropdown.Trigger
        variant="ghost"
        size="icon-xs"
        aria-label={t('notificationsInbox.displayOptions')}
        tooltip={t('notificationsInbox.displayOptions')}
      >
        <SlidersHorizontalIcon class="size-4" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-48 max-w-72">
        <Show when={props.layout}>
          {(layout) => (
            <Dropdown.Group>
              <Dropdown.GroupLabel>
                {t('notificationsInbox.layout')}
              </Dropdown.GroupLabel>
              <Dropdown.RadioGroup
                value={layout().value}
                onChange={(value) =>
                  layout().onChange(value === 'feed' ? 'feed' : 'list')
                }
              >
                <LayoutItem
                  value="list"
                  label={t('notificationsInbox.layoutList')}
                />
                <LayoutItem
                  value="feed"
                  label={t('notificationsInbox.layoutFeed')}
                />
              </Dropdown.RadioGroup>
            </Dropdown.Group>
          )}
        </Show>
        <Show when={!isFeed()}>
          <Dropdown.Group>
            {/* The box always shows, as on the filter menu's Type options. */}
            <Dropdown.CheckboxItem
              checked={props.condensed}
              closeOnSelect={false}
              onChange={props.onCondensedChange}
              indicator={
                <span
                  aria-hidden="true"
                  class="-my-1.5 -ml-2 inline-flex self-stretch items-center pl-2 pr-1"
                >
                  <InlineCheckbox checked={props.condensed} />
                </span>
              }
            >
              <span class="min-w-0 flex-1 truncate">
                {t('notificationsInbox.condensed')}
              </span>
            </Dropdown.CheckboxItem>
          </Dropdown.Group>
        </Show>
        <Dropdown.Group>
          <Dropdown.Item onSelect={() => props.onOpenSettings()}>
            <span class="min-w-0 truncate">
              {t('notificationsInbox.settingsItem')}
            </span>
          </Dropdown.Item>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
