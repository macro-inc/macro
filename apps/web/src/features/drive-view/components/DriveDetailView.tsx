import {
  EntityDetail,
  entityDetailBlockType,
  entityDetailHostsSplitHeader,
  entityDetailOpensMarkdown,
} from '@app/components/entity-detail/EntityDetail';
import { EntityDetailBreadcrumbItem } from '@app/components/entity-detail/EntityDetailBreadcrumbItem';
import { EntityDetailFrame } from '@app/components/entity-detail/EntityDetailFrame';
import {
  type EntityDetailNavigationEntry,
  type EntityDetailTarget,
  entityDetailTarget,
} from '@app/components/entity-detail/entity-detail-target';
import { ViewBreadcrumbs, ViewShell } from '@app/components/view-shell';
import { useSplitRouter } from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import { MarkdownDetailBreadcrumbItem } from '@block-md/component/MarkdownDetailBreadcrumbItem';
import { parkedDocumentPages } from '@block-md/leave-deleted-markdown-block';
import type { MarkdownDocumentKind } from '@block-md/types';
import { SidePanel } from '@components/app/side-panel';
import {
  paneOf,
  type SplitId,
} from '@components/app/split-layout/layoutManager';
import {
  returnSplitToRecentListView,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import {
  leaveDeletedEntry,
  showsDocument,
} from '@components/app/split-layout/leave-deleted-entry';
import { ShareTrigger } from '@core/component/TopBar/ShareButton';
import { useDocumentShareModal } from '@core/component/TopBar/shareModal';
import { UnavailableFileMenu } from '@core/component/views/shared/unavailable-file-menu';
import { fireAndForget } from '@core/util/fireAndForget';
import { Skeleton } from '@ui/components/Skeleton';
import { For, Match, Show, Switch } from 'solid-js';
import { useOptionalDriveView } from '../context/drive-context';
import { driveLocationBreadcrumbs } from '../core/breadcrumbs';
import { useDriveDetailNavigation } from '../drive-detail-navigation';
import { FileDetailBreadcrumbItem } from '../views/FileDetailBreadcrumbItem';
import { DetailErrorBoundary, MarkdownDetail } from '../views/MarkdownDetail';
import { DriveBreadcrumbsOutlet } from './DriveBreadcrumbs';
import { FileDetailUnavailableHeader } from './FileDetail';

function DriveDetailAncestorBreadcrumbs(props: { orderOffset: number }) {
  const navigationStack = useDriveDetailNavigation();
  const ancestors = () => navigationStack.entries().slice(0, -1);

  return (
    <For each={ancestors()}>
      {(entry, index) => (
        <EntityDetailBreadcrumbItem
          entry={entry}
          order={props.orderOffset + index()}
        />
      )}
    </For>
  );
}

type DocumentDetailTarget = Extract<EntityDetailTarget, { type: 'document' }>;

function useLeaveDeletedDocument() {
  const router = useSplitRouter();
  const panel = useSplitPanelOrThrow();
  const navigationStack = useDriveDetailNavigation();
  const leave = async (documentId: string) => {
    await router.settled();
    return leaveDeletedEntry(router, showsDocument(router.routes, documentId), [
      { pane: paneOf(panel.handle.id), openList: navigationStack.pop },
      ...parkedDocumentPages(router, documentId, (pane) => {
        const handle = globalSplitManager()?.getSplit(
          pane as string as SplitId
        );
        if (handle) returnSplitToRecentListView(handle, { replace: true });
      }),
    ]);
  };
  return (documentId: string) => fireAndForget(leave(documentId), 'drive-view');
}

function markdownKind(target: DocumentDetailTarget): MarkdownDocumentKind {
  const kind = target.subType?.type;
  if (kind === 'task' || kind === 'snippet' || kind === 'skill') return kind;
  return 'document';
}

/**
 * Spreadsheets, databases and forms use their live block in PreviewPanel,
 * which supplies its own title, sharing controls and the enclosing ViewShell's
 * sidebar toggle.
 */
function hasBlockHeader(target: EntityDetailTarget) {
  return (
    target.type === 'database' ||
    target.type === 'form' ||
    entityDetailBlockType(target) === 'spreadsheet'
  );
}

function DriveDetailTopBar() {
  const navigationStack = useDriveDetailNavigation();
  const panel = useSplitPanelOrThrow();
  const activeDetail = () => {
    const target = navigationStack.active()?.data;
    const blockType = target ? entityDetailBlockType(target) : undefined;
    return target?.type === 'document' && blockType
      ? { target, blockType }
      : undefined;
  };
  const openShare = useDocumentShareModal(() => {
    const detail = activeDetail();
    if (!detail) return;
    return {
      documentId: detail.target.id,
      blockAlias: detail.blockType,
    };
  });

  return (
    <ViewShell.TopBar class="touch:flex">
      <ViewShell.TopBarTitle>
        <DriveBreadcrumbsOutlet
          aria-label="File location"
          fallback={<Skeleton.Breadcrumb label="Loading location" />}
        />
      </ViewShell.TopBarTitle>
      <ViewShell.TopBarActions>
        <SidePanel.HeaderActionsOutlet />
        <Show when={activeDetail()}>
          {(detail) => (
            <ShareTrigger
              onClick={openShare}
              id={detail().target.id}
              blockType={detail().blockType}
              hotkeyScope={panel.splitHotkeyScope}
            />
          )}
        </Show>
        <SidePanel.Toggle />
      </ViewShell.TopBarActions>
    </ViewShell.TopBar>
  );
}

function StackEntityDetail(props: {
  entry: EntityDetailNavigationEntry;
  order: number;
}) {
  const navigationStack = useDriveDetailNavigation();
  const leaveDeleted = useLeaveDeletedDocument();
  const onDeleted = () => leaveDeleted(props.entry.data.id);
  const markdownTarget = () => {
    const target = props.entry.data;
    return target.type === 'document' && entityDetailOpensMarkdown(target)
      ? target
      : undefined;
  };

  const duplicate = (target: DocumentDetailTarget, id: string, name: string) =>
    navigationStack.navigate(
      entityDetailTarget.document({
        id,
        fileType: 'md',
        subType: target.subType,
        fallbackName: name,
      })
    );

  return (
    <Switch>
      <Match when={markdownTarget()}>
        {(target) => {
          const kind = () => markdownKind(target());
          return (
            <MarkdownDetail
              documentId={target().id}
              kind={kind()}
              fallbackName={target().fallbackName}
              onDuplicate={(id, name) => duplicate(target(), id, name)}
              onDelete={onDeleted}
            >
              {(context) => (
                <MarkdownDetailBreadcrumbItem
                  value={props.entry.value}
                  metadata={props.entry.data}
                  order={props.order}
                  documentId={target().id}
                  kind={kind()}
                  fallbackName={target().fallbackName}
                  ownerId={context.data.metadata.owner}
                  projectId={context.data.metadata.projectId ?? undefined}
                  appearance={context.data.metadata.appearance}
                  onClose={onDeleted}
                  onDuplicate={(id, name) => duplicate(target(), id, name)}
                />
              )}
            </MarkdownDetail>
          );
        }}
      </Match>
      <Match when={true}>
        <EntityDetail
          target={props.entry.data}
          onClose={onDeleted}
          onDuplicate={(id, name) => {
            const target = props.entry.data;
            if (target.type !== 'document') return;
            navigationStack.navigate(
              entityDetailTarget.document({
                id,
                fileType: target.fileType,
                subType: target.subType,
                fallbackName: name,
              })
            );
          }}
          previewHeaderLeading={
            <Show when={hasBlockHeader(props.entry.data) && props.order > 0}>
              <DriveBreadcrumbsOutlet
                aria-label="File location"
                class="max-w-[min(40vw,24rem)] overflow-hidden"
              >
                <ViewBreadcrumbs.Separator />
              </DriveBreadcrumbsOutlet>
            </Show>
          }
        >
          {(context) => {
            if (context.type !== 'document') return null;
            return (
              <FileDetailBreadcrumbItem
                download={context.download}
                value={props.entry.value}
                metadata={props.entry.data}
                order={props.order}
                documentMetadata={context.documentMetadata}
                userAccessLevel={context.userAccessLevel}
                blockType={entityDetailBlockType(props.entry.data)!}
                operations={context.operations}
                fallbackName={props.entry.data.fallbackName}
                onClose={onDeleted}
                onDuplicate={(id, name) => {
                  const target = props.entry.data;
                  if (target.type !== 'document') return;
                  navigationStack.navigate(
                    entityDetailTarget.document({
                      id,
                      fileType: target.fileType,
                      subType: target.subType,
                      fallbackName: name,
                    })
                  );
                }}
              />
            );
          }}
        </EntityDetail>
      </Match>
    </Switch>
  );
}

/** The breadcrumb of a file that can't be shown: its name and its menu. */
export function DriveUnavailableBreadcrumb(props: {
  entry: EntityDetailNavigationEntry;
  order: number;
  onDelete: () => void;
}) {
  return (
    // Only the entry's own file view, not one nested in a block.
    <Show
      when={
        entityDetailHostsSplitHeader(props.entry.data) &&
        entityDetailBlockType(props.entry.data)
      }
    >
      {(entityKind) => (
        <EntityDetailBreadcrumbItem
          entry={props.entry}
          order={props.order}
          setsSplitDisplayName
          fileMenu={
            <UnavailableFileMenu
              documentId={props.entry.data.id}
              entityKind={entityKind()}
              onDelete={props.onDelete}
            />
          }
        />
      )}
    </Show>
  );
}

export function DriveDetailView() {
  const drive = useOptionalDriveView();
  const navigationStack = useDriveDetailNavigation();
  const leaveDeleted = useLeaveDeletedDocument();
  const breadcrumbOrderOffset = () =>
    drive && navigationStack.showsLocation()
      ? driveLocationBreadcrumbs(
          drive.state.value().location,
          drive.sidebar.folders()
        ).length
      : 0;
  const activeOrder = () =>
    breadcrumbOrderOffset() + navigationStack.entries().length - 1;
  const activeHasBlockHeader = () => {
    const target = navigationStack.active()?.data;
    return target !== undefined && hasBlockHeader(target);
  };
  return (
    <>
      <DriveDetailAncestorBreadcrumbs orderOffset={breadcrumbOrderOffset()} />
      <SidePanel.Root floating>
        <EntityDetailFrame
          target={navigationStack.active()?.data}
          topBar={
            <Show when={!activeHasBlockHeader()}>
              <DriveDetailTopBar />
            </Show>
          }
        >
          <Show when={navigationStack.active()}>
            {(entry) => (
              <DetailErrorBoundary
                entityType={entry().data.type}
                entityId={entry().data.id}
              >
                <FileDetailUnavailableHeader
                  value={() => (
                    <DriveUnavailableBreadcrumb
                      entry={entry()}
                      order={activeOrder()}
                      onDelete={() => leaveDeleted(entry().data.id)}
                    />
                  )}
                >
                  <StackEntityDetail entry={entry()} order={activeOrder()} />
                </FileDetailUnavailableHeader>
              </DetailErrorBoundary>
            )}
          </Show>
        </EntityDetailFrame>
      </SidePanel.Root>
    </>
  );
}
