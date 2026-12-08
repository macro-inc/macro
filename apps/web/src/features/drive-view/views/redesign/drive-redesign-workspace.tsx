import { CollectionPanes, ViewShell } from '@app/components/view-shell';
import { FolderDropZone } from '@app/features/next-soup/actions';
import { SplitRouter } from '@app/lib/split-router';
import { SplitPanel } from '@components/app/split-panel';
import {
  createEffect,
  createMemo,
  createSignal,
  type JSX,
  Match,
  on,
  Suspense,
  Switch,
} from 'solid-js';
import { DriveFileDropzone } from '../../components/drive-file-dropzone';
import { DriveDetailSkeleton } from '../../components/file-detail-skeleton';
import { DriveContentSkeleton } from '../../components/redesign/drive-empty-state';
import { useDriveView } from '../../context/drive-context';
import { useDriveRedesign } from '../../context/drive-redesign-context';
import { driveLocationBreadcrumbs } from '../../core/breadcrumbs';
import { useDriveDetailNavigation } from '../../drive-detail-navigation';
import { DriveCreateContextMenu } from '../../drive-redesign-create-menu';
import { DriveBreadcrumbs } from '../drive-breadcrumbs';
import { DriveProjectInlineView } from './drive-project-inline-view';
import { DriveRedesignGrid } from './drive-redesign-grid';
import {
  type DriveHeaderProjectMode,
  DriveRedesignHeader,
} from './drive-redesign-header';
import { DriveRedesignList } from './drive-redesign-list';
import { DriveRedesignSidebar } from './drive-redesign-sidebar';
import { DriveRedesignStarred } from './drive-redesign-starred';
import { DriveRedesignTrash } from './drive-redesign-trash';

/**
 * Desktop Drive Redesign workspace: pairs the redesigned navigation sidebar,
 * single-row drop-target breadcrumb header, and List/Grid/Starred/Trash
 * views.
 */
export function DriveRedesignWorkspace(props: { tour?: JSX.Element }) {
  const { state, sidebar, actions, projectFoldersEnabled } = useDriveView();
  const { preferences, inlineEdit, host } = useDriveRedesign();
  const navigation = useDriveDetailNavigation();
  const [projectMode, setProjectMode] =
    createSignal<DriveHeaderProjectMode>('files');

  createEffect(
    on(
      () => state.projectId(),
      () => setProjectMode('files')
    )
  );

  const activeProjectInitiativeId = createMemo(() => {
    if (!projectFoldersEnabled?.()) return undefined;
    const id = state.projectId();
    if (!id) return undefined;
    return (
      sidebar.folders().find((folder) => folder.id === id)?.initiativeId ??
      undefined
    );
  });

  const breadcrumbs = createMemo(() =>
    navigation.showsLocation()
      ? driveLocationBreadcrumbs(state.value().location, sidebar.folders())
      : []
  );

  const location = () => state.value().location;

  const isTrash = () => {
    const loc = location();
    return loc.kind === 'tab' && loc.tab === 'trash';
  };

  const isStarred = () => {
    const loc = location();
    return loc.kind === 'tab' && loc.tab === 'starred';
  };

  const startInlineFolder = () => {
    if (isTrash() || isStarred()) {
      state.selectTab('owned');
    }
    inlineEdit.startCreateFolder({
      parentId: state.projectId() ?? null,
      surface: preferences.viewMode(),
    });
  };

  return (
    <DriveBreadcrumbs entries={breadcrumbs()}>
      <SplitPanel.Root>
        <SplitPanel.Body>
          <ViewShell.Root
            contentLayout="collection"
            asidePreferenceKey="documents"
            resizable
            aside={{ preserveDuringResize: false }}
            main={{ preferredWidth: 680 }}
          >
            <ViewShell.Aside>
              <DriveRedesignSidebar onStartInlineFolder={startInlineFolder} />
            </ViewShell.Aside>

            <CollectionPanes
              hasDetail={Boolean(
                navigation.active() || navigation.activeCallId()
              )}
              list={
                <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden">
                  <DriveRedesignHeader
                    onStartInlineFolder={startInlineFolder}
                    projectMode={projectMode}
                    onProjectModeChange={setProjectMode}
                  />
                  {props.tour}
                  <ViewShell.Content>
                    <div class="flex size-full min-h-0 min-w-0 flex-row overflow-hidden">
                      <div class="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
                        <Suspense
                          fallback={
                            <DriveContentSkeleton
                              mode={preferences.viewMode()}
                            />
                          }
                        >
                          <FolderDropZone
                            folderId={state.projectId()}
                            onMove={host.moveEntitiesWithUndo}
                          >
                            <DriveFileDropzone onDrop={actions.dropFiles}>
                              <DriveCreateContextMenu
                                disabled={isTrash() || isStarred()}
                                onStartInlineFolder={startInlineFolder}
                              >
                                <Switch>
                                  <Match when={isTrash()}>
                                    <DriveRedesignTrash />
                                  </Match>
                                  <Match when={isStarred()}>
                                    <DriveRedesignStarred />
                                  </Match>
                                  <Match
                                    when={
                                      activeProjectInitiativeId() &&
                                      projectMode() !== 'files'
                                        ? {
                                            id: activeProjectInitiativeId()!,
                                            mode: projectMode() as
                                              | 'tasks'
                                              | 'overview',
                                          }
                                        : undefined
                                    }
                                  >
                                    {(inline) => (
                                      <DriveProjectInlineView
                                        initiativeId={inline().id}
                                        mode={inline().mode}
                                      />
                                    )}
                                  </Match>
                                  <Match
                                    when={preferences.viewMode() === 'grid'}
                                  >
                                    <DriveRedesignGrid
                                      onStartInlineFolder={startInlineFolder}
                                    />
                                  </Match>
                                  <Match when={true}>
                                    <DriveRedesignList
                                      onStartInlineFolder={startInlineFolder}
                                    />
                                  </Match>
                                </Switch>
                              </DriveCreateContextMenu>
                            </DriveFileDropzone>
                          </FolderDropZone>
                        </Suspense>
                      </div>
                    </div>
                  </ViewShell.Content>
                </div>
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
