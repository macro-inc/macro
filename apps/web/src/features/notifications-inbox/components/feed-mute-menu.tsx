import { t } from '@app/lib/i18n';
import {
  NotificationMuteMenu,
  type NotificationMuteMenuProps,
} from '@notifications/components/NotificationMuteMenu';
import { Dropdown } from '@ui';

/**
 * Mute on a card: the app's shared mute menu (forever, the timed presets, a
 * custom time, Only @mentions where a channel takes it), or Unmute once the
 * row's entity is muted.
 */
export function FeedMuteMenu(props: { menu: NotificationMuteMenuProps }) {
  return (
    <Dropdown placement="top-start">
      <Dropdown.Trigger variant="ghost" size="sm">
        {props.menu.muted
          ? t('channelSections.unmute')
          : t('channelSections.mute')}
      </Dropdown.Trigger>
      <Dropdown.Content class="min-w-56 max-w-72">
        <Dropdown.Group>
          <NotificationMuteMenu {...props.menu} />
        </Dropdown.Group>
      </Dropdown.Content>
    </Dropdown>
  );
}
