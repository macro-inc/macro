import { CollectionPanes, ViewShell } from '@app/components/view-shell';
import { MobileListLayout } from '@app/components/view-shell/MobileListLayout';
import { FolderDropZone } from '@app/features/next-soup/actions';
import { SplitRouter } from '@app/lib/split-router';
import { SplitPanel } from '@components/app/split-panel';
import { createMemo, type JSX, Show, Suspense } from 'solid-js';
import { DriveFileDropzone } from '../components/drive-file-dropzone';
import { DriveDetailSkeleton } from '../components/file-detail-skeleton';
import { DriveContentSkeleton } from '../components/redesign/drive-empty-state';
import { useDriveView } from '../context/drive-context';
import { driveLocationBreadcrumbs } from '../core/breadcrumbs';
import { useDriveDetailNavigation } from '../drive-detail-navigation';
import { DriveBreadcrumbs } from './drive-breadcrumbs';
import {
  DriveFolderHierarchy,
  DriveFolderPath,
  useDriveFolderHierarchyVisible,
} from './drive-folder-hierarchy';
import { DriveHeader } from './drive-header';
import { DriveList } from './drive-list';
import { DriveMobileControls } from './drive-mobile-controls';
import { DriveSidebar } from './drive-sidebar';

function DriveBrowser() {
  const folderHierarchy = useDriveFolderHierarchyVisible();

  return (
    <Show when={folderHierarchy()} fallback={<DriveList />}>
      <DriveFolderHierarchy />
    </Show>
  );
}

export function DriveWorkspace(props: { tour?: JSX.Element }) {
  const { state, sidebar, actions } = useDriveView();

  const navigation = useDriveDetailNavigation();

  const breadcrumbs = createMemo(() =>
    navigation.showsLocation()
      ? driveLocationBreadcrumbs(state.value().location, sidebar.folders())
      : []
  );

  return (
    <DriveBreadcrumbs entries={breadcrumbs()}>
      <SplitPanel.Root>
        <SplitPanel.Body>
          <ViewShell.Root
            contentLayout="collection"
            asidePreferenceKey="documents"
            resizable
            aside={{ preserveDuringResize: false }}
            main={{ preferredWidth: 640 }}
          >
            <ViewShell.Aside>
              <DriveSidebar />
            </ViewShell.Aside>
            <CollectionPanes
              hasDetail={!!navigation.active() || !!navigation.activeCallId()}
              returnToList={() => navigation.clear()}
              list={
                <MobileListLayout
                  header={
                    <div class="flex min-w-0 flex-col gap-1">
                      <DriveMobileControls />
                      <DriveFolderPath />
                    </div>
                  }
                >
                  <DriveHeader />
                  {props.tour}
                  <ViewShell.Content>
                    <Suspense fallback={<DriveContentSkeleton mode="list" />}>
                      <FolderDropZone folderId={state.projectId()}>
                        <DriveFileDropzone onDrop={actions.dropFiles}>
                          <DriveBrowser />
                        </DriveFileDropzone>
                      </FolderDropZone>
                    </Suspense>
                  </ViewShell.Content>
                </MobileListLayout>
              }
            >
              <Suspense fallback={<DriveDetailSkeleton />}>
                <SplitRouter.Outlet />
              </Suspense>
            </CollectionPanes>
          </ViewShell.Root>
        </SplitPanel.Body>
      </SplitPanel.Root>
    </DriveBreadcrumbs>
  );
}
