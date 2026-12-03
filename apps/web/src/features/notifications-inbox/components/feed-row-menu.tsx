import { t } from '@app/lib/i18n';
import SplitIcon from '@icon/system/regular/columns.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import {
  NotificationMuteMenu,
  type NotificationMuteMenuProps,
} from '@notifications/components/NotificationMuteMenu';
import { Dropdown } from '@ui';
import { Show } from 'solid-js';

type FeedRowMenuProps = {
  /** Copies the link to what the row is about; false when nothing was copied. */
  onCopyLink: () => Promise<boolean>;
  onOpenInNewSplit: () => void;
  /** The app's mute menu for what the row is about, when it can be muted. */
  muteMenu: NotificationMuteMenuProps | undefined;
  /** The app's Mark Unread, where it has one to offer. */
  onMarkUnread: (() => void) | undefined;
};

/**
 * The rest of what a reader can do with a row, behind the rail's More button:
 * the entity menus' own actions, under their own names and icons, and the
 * app's shared mute menu (forever, the timed presets, a custom time, Only
 * @mentions where a channel takes it), or Unmute once the row's entity is
 * muted.
 */
export function FeedRowMenu(props: FeedRowMenuProps) {
  return (
    <Dropdown placement="left-start">
      <Dropdown.Trigger
        size="icon-xl"
        variant="secondary"
        aria-label={t('notificationsInbox.moreActions')}
        tooltip={t('notificationsInbox.moreActions')}
      >
        <DotsThreeIcon class="size-6" />
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-56 max-w-72">
        <Dropdown.Group>
          <Dropdown.CopyItem
            icon={<LinkIcon class="size-4 shrink-0" />}
            onCopy={props.onCopyLink}
          >
            <span class="min-w-0 flex-1 truncate">
              {t('entityActions.copyLink')}
            </span>
          </Dropdown.CopyItem>
          <Dropdown.Item onSelect={() => props.onOpenInNewSplit()}>
            <SplitIcon class="size-4 shrink-0" />
            <span class="min-w-0 flex-1 truncate">
              {t('entityActions.openInNewSplit')}
            </span>
          </Dropdown.Item>
          <Show when={props.muteMenu}>
            {(menu) => <NotificationMuteMenu {...menu()} />}
          </Show>
          <Show when={props.onMarkUnread}>
            {(markUnread) => (
              <Dropdown.Item onSelect={() => markUnread()()}>
                <EnvelopeIcon class="size-4 shrink-0" />
                <span class="min-w-0 flex-1 truncate">
                  {t('entityActions.markUnread')}
                </span>
              </Dropdown.Item>
            )}
          </Show>
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
