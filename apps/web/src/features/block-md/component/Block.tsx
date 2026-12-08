import { markdownEntityFromMetadata } from '@app/features/entity-appearance/queries/document-appearance';
import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { useSplitRouter } from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import { useGlobalNotificationSource } from '@components/app/GlobalAppState';
import { SidePanel } from '@components/app/side-panel';
import type { SplitId } from '@components/app/split-layout/layoutManager';
import {
  returnSplitToRecentListView,
  useCanAutofocusSplitContent,
  useSplitPanelOrThrow,
} from '@components/app/split-layout/layoutUtils';
import { useNavigatedFromJK } from '@components/app/useNavigatedFromJK';
import { useBlockAliasedName, useBlockId, useIsNestedBlock } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { ENABLE_MARKDOWN_SIDE_PANEL } from '@core/constant/featureFlags';
import { blockDataSignal as blockLoaderDataSignal } from '@core/internal/BlockLoader';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMethodRegistration } from '@core/orchestrator';
import { blockHotkeyScopeSignal } from '@core/signal/blockElement';
import {
  blockErrorSignal,
  blockHandleSignal,
  blockMetadataSignal,
  blockSourceSignal,
} from '@core/signal/load';
import {
  useCanComment,
  useCanEdit,
  useGetPermissions,
  useIsDocumentOwner,
} from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { fireAndForget } from '@core/util/fireAndForget';
import type { DocumentEntity } from '@entity';
import { DocumentNotificationReadMarker } from '@notifications';
import { Property } from '@property';
import { AssigneeEditorProvider } from '@property/agent-assignee/assignee-editor-context';
import { Show, Suspense } from 'solid-js';
import { createMarkdownDocumentState } from '../context/markdown-document-state';
import type { MarkdownData } from '../definition';
import { leaveDeletedMarkdownBlock } from '../leave-deleted-markdown-block';
import { createMarkdownRouteNavigation } from '../primitives/create-markdown-route-navigation';
import { loadMarkdownCachedSnapshot } from '../queries/markdown-document-operations';
import type { MarkdownDocumentKind, MarkdownDocumentSource } from '../types';
import { MarkdownHeader } from '../views/markdown-header';
import { MobileMarkdownHeader } from '../views/mobile/markdown-header';
import { FindAndReplace } from './FindAndReplace';
import { MarkdownDocument, MarkdownDocumentContent } from './MarkdownDocument';
import { MarkdownSkeleton } from './MarkdownSkeleton';
import { ModalsProvider } from './ModalsProvider';
import { MarkdownSidePanelSections } from './sidepanel/MarkdownSidePanelSections';
import { useTaskBranchNameHotkey } from './useTaskBranchNameHotkey';

export interface BlockMarkdownProps {
  /**
   * A Loro snapshot to load while waiting for a remote snapshot.
   */
  optimisticSnapshot?: Uint8Array<ArrayBufferLike>;
}

export default function MarkdownBlockAdapter(props: BlockMarkdownProps) {
  useBlockEntityCommands();

  const documentId = useBlockId();
  const router = useSplitRouter();
  const split = useSplitPanelOrThrow();
  const leaveDeleted = () =>
    fireAndForget(
      leaveDeletedMarkdownBlock(router, documentId, (options, pane) => {
        const handle = pane
          ? globalSplitManager()?.getSplit(pane as string as SplitId)
          : split.handle;
        if (handle) returnSplitToRecentListView(handle, options);
      }),
      'block-md'
    );
  const canAutofocus = useCanAutofocusSplitContent();
  const { navigatedFromJK } = useNavigatedFromJK();
  const currentBlockName = useBlockAliasedName();
  const kind: MarkdownDocumentKind =
    currentBlockName === 'task' ||
    currentBlockName === 'snippet' ||
    currentBlockName === 'skill'
      ? currentBlockName
      : 'document';
  useTaskBranchNameHotkey({
    documentId: () => documentId,
    kind: () => kind,
    scopeId: blockHotkeyScopeSignal.get,
  });
  const persistedName = useBlockDocumentName('');
  const fallbackName = useBlockDocumentName();
  const markdownState = createMarkdownDocumentState();
  if (!useIsNestedBlock())
    createMarkdownRouteNavigation(
      () => documentId,
      markdownState.params.navigate
    );
  createMethodRegistration(blockHandleSignal.get, {
    goToLocationFromParams: markdownState.params.navigate,
  });
  const notificationSource = useGlobalNotificationSource();

  const rawData = blockLoaderDataSignal.get;
  const data = () => {
    const value = rawData() as
      | (MarkdownData & { __block?: string })
      | undefined;
    return value?.__block === 'md' ? value : undefined;
  };
  const source = blockSourceSignal.get;
  const documentSource = (): MarkdownDocumentSource => {
    const loaded = data();
    if (!loaded) return { type: 'loading' };

    const loadedSource = source();
    if (loadedSource?.type === 'sync-service' && loaded.syncSource) {
      return { type: 'sync', source: loaded.syncSource };
    }
    if (loadedSource?.type === 'dss' && loaded.dssFile) {
      return { type: 'dss', file: loaded.dssFile };
    }

    return { type: 'loading' };
  };
  const collaborationStatus = () => {
    const source = documentSource();
    return source.type === 'sync' ? source.source.status() : undefined;
  };

  const setLoadError = blockErrorSignal.set;
  const canComment = useCanComment();
  const canEdit = useCanEdit();
  const isOwner = useIsDocumentOwner();
  const permissions = useGetPermissions();

  const documentEntity = (): DocumentEntity | undefined => {
    const metadata = blockMetadataSignal();
    if (
      (kind !== 'document' && kind !== 'snippet') ||
      !metadata ||
      metadata.documentId !== documentId
    )
      return;
    return markdownEntityFromMetadata(
      metadata,
      persistedName() ?? metadata.documentName ?? ''
    );
  };
  return (
    <DocumentBlockContainer loadingFallback={<MarkdownSkeleton />}>
      <MarkdownDocument
        documentId={documentId}
        kind={kind}
        entity={documentEntity()}
        state={markdownState}
        documentSource={documentSource()}
        permissions={{
          canComment: canComment(),
          canEdit: canEdit(),
          isOwner: isOwner(),
        }}
        persistedName={persistedName()}
        fallbackName={fallbackName()}
      >
        <ModalsProvider>
          {/* On touch devices the Assignees menu is a touch sheet. */}
          <AssigneeEditorProvider
            editor={isTouchDevice() ? Property.SheetEditor : undefined}
          >
            <SidePanel.Layout floating>
              <Show when={ENABLE_MARKDOWN_SIDE_PANEL}>
                <MarkdownSidePanelSections />
              </Show>
              <div class="flex flex-col size-full">
                <div class="relative shrink-0">
                  <Suspense fallback={null}>
                    <Show
                      when={isTouchDevice()}
                      fallback={
                        <MarkdownHeader
                          collaborationStatus={collaborationStatus}
                        />
                      }
                    >
                      <MobileMarkdownHeader
                        collaborationStatus={collaborationStatus}
                        permissions={permissions()}
                        onDelete={
                          kind === 'document' || kind === 'task'
                            ? leaveDeleted
                            : undefined
                        }
                      />
                    </Show>
                  </Suspense>
                  <Suspense fallback={null}>
                    <div class="absolute right-4 top-1.5 z-action-menu flex justify-end">
                      <FindAndReplace
                        hotkeyScope={blockHotkeyScopeSignal.get()}
                      />
                    </div>
                  </Suspense>
                </div>
                <DocumentNotificationReadMarker
                  notificationSource={notificationSource}
                  documentId={documentId}
                />
                <MarkdownDocumentContent
                  hotkeyScope={blockHotkeyScopeSignal.get()}
                  autoFocus={canAutofocus && !navigatedFromJK()}
                  doInitialSync={data()?.doInitialSync}
                  optimisticSnapshot={props.optimisticSnapshot}
                  loadCachedSnapshot={() =>
                    loadMarkdownCachedSnapshot(documentId)
                  }
                  onDataReady={() => setLoadError(null)}
                />
              </div>
            </SidePanel.Layout>
          </AssigneeEditorProvider>
        </ModalsProvider>
      </MarkdownDocument>
    </DocumentBlockContainer>
  );
}
