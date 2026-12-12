import {
  ListFilterDropdown,
  useViewControlHotkeys,
} from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import { createSignal } from 'solid-js';
import { useDriveFilters } from '../filters/use-drive-filters';

export type DriveFilterMenuProps = {
  grouped?: boolean;
  /** The header hid the menu for lack of room, so its hotkey has nothing to open beside. */
  hidden?: boolean;
};

export function DriveFilterMenu(props: DriveFilterMenuProps = {}) {
  const filters = useDriveFilters();

  const panel = useSplitPanelOrThrow();

  const [open, setOpen] = createSignal(false);

  useViewControlHotkeys({
    scopeId: panel.splitHotkeyScope,
    enabled: panel.isPanelActive,
    filter: {
      description: () => t('drive.filterFiles'),

      condition: () => !props.hidden,

      run: () => {
        setOpen(true);

        return true;
      },
    },
  });

  return (
    <ListFilterDropdown
      grouped={props.grouped}
      size={filters.activeCount() ? 'md' : 'icon-md'}
      label={t('drive.filterFiles')}
      activeCount={filters.activeCount()}
      open={open()}
      onOpenChange={setOpen}
      groups={filters.groups()}
      onClear={filters.clear}
      isSelected={filters.isSelected}
      selectedIds={filters.selectedIds}
      onSelectionChange={filters.setSelected}
    />
  );
}
