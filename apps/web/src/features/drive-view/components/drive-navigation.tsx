import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import ClockIcon from '@icon/system/regular/clock.svg';
import FilesIcon from '@icon/system/regular/files.svg';
import StarIcon from '@icon/system/regular/star.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import UsersIcon from '@icon/system/regular/users.svg';
import { For, type ParentComponent } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { DRIVE_TABS, type DriveLocation, type DriveTab } from '../core/types';

const icons = {
  owned: FilesIcon,
  recent: ClockIcon,
  shared: UsersIcon,
  starred: StarIcon,
  trash: TrashIcon,
} satisfies Record<DriveTab, typeof FilesIcon>;

export type DriveLocationMenu = ParentComponent<{ location: DriveLocation }>;

export function DriveNavigation(props: {
  location: DriveLocation;
  onNavigate: (tab: DriveTab) => void;
  locationMenu: DriveLocationMenu;
}) {
  return (
    <ViewSidebar.Nav aria-label={t('viewMenus.driveViews')}>
      <For each={DRIVE_TABS}>
        {(tab) => (
          <props.locationMenu location={{ kind: 'tab', tab: tab.id }}>
            <ViewSidebar.Item
              active={
                props.location.kind === 'tab' && props.location.tab === tab.id
              }
              onClick={() => props.onNavigate(tab.id)}
            >
              <ViewSidebar.Icon>
                <Dynamic
                  component={icons[tab.id]}
                  class="size-4 shrink-0"
                  aria-hidden="true"
                />
              </ViewSidebar.Icon>
              <span class="truncate">{tab.label}</span>
            </ViewSidebar.Item>
          </props.locationMenu>
        )}
      </For>
    </ViewSidebar.Nav>
  );
}
