import { ViewShell, ViewSidebar } from '@app/components/view-shell';
import { Show } from 'solid-js';
import { useDriveView } from '../context/drive-context';
import { driveLocationLabel } from '../core/location-label';
import { DriveFilterDrawer } from './drive-filter-drawer';
import { useDriveFolderHierarchyVisible } from './drive-folder-hierarchy';

/** Touch list controls; Drive's tabs and folders live in the sidebar sheet. */
export function DriveMobileControls() {
  const { state, sidebar } = useDriveView();
  const folderHierarchy = useDriveFolderHierarchyVisible();

  return (
    <div class="flex h-10 min-w-0 flex-1 items-center gap-2">
      <ViewSidebar.Toggle action="expand" presentation="pill" />
      <ViewShell.PaneTitle>
        {driveLocationLabel(state.value().location, sidebar.folders())}
      </ViewShell.PaneTitle>
      <div class="pointer-events-auto ml-auto flex shrink-0 items-center gap-2">
        <Show when={!folderHierarchy()}>
          <DriveFilterDrawer />
        </Show>
        <ViewShell.HidePaneButton />
      </div>
    </div>
  );
}
