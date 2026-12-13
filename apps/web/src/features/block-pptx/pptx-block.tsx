/**
 * The pptx block: app chrome (header, file menu, sharing) around the
 * presentation editor, wired to the worker engine, sync service, and
 * `office_runtime` assets/exports.
 */

import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { useFlow, usePending } from '@app/observability/flow';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import {
  createRibbonTabsOnlyStorage,
  createRibbonTabsOnlyStore,
} from '@core/component/OfficeRibbon/tabs-only';
import {
  PaneFrameContext,
  SidePaneFrame,
} from '@core/component/OfficeSidePane/frame';
import { SheetPaneFrame } from '@core/component/OfficeSidePane/sheet';
import { toast } from '@core/component/Toast/Toast';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { useAuthor, useUserId } from '@core/context/user';
import { createGoogleFontSource } from '@core/fonts/google-source';
import { blockDataSignal } from '@core/internal/BlockLoader';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import type { OpcAssetDescriptor } from '@core/pptx-engine/types';
import { blockMetadataSignal } from '@core/signal/load';
import { useCanEdit, useGetPermissions } from '@core/signal/permissions';
import { getDisplayName, tryMacroId } from '@core/user';
import {
  useBlockDocumentDownloadName,
  useBlockDocumentName,
} from '@core/util/currentBlockDocumentName';
import { fireAndForget } from '@core/util/fireAndForget';
import { downloadFile } from '@filesystem/download';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import type { Span } from '@macro-inc/observability';
import {
  createOfficeAssetObjectUrl,
  downloadOfficeExport,
  fetchOfficeAssetBlob,
  openOfficeDocument,
  PPTX_MIME,
  uploadOfficeAsset,
} from '@queries/storage/office-runtime';
import type { DocumentSyncAuthorization } from '@service-sync/source/authorization';
import { Button } from '@ui/components/Button';
import type { LoroDoc } from 'loro-crdt';
import {
  createSignal,
  type JSX,
  Match,
  onCleanup,
  onMount,
  Show,
  Switch,
} from 'solid-js';
import {
  DesktopEditorLayout,
  EditorLayoutContext,
} from './components/editor-layout';
import { PptxSkeleton } from './components/pptx-skeleton';
import {
  type PptxEditorContext,
  PptxEditorProvider,
  type PresentationCollaboration,
  type PresentationEngine,
} from './context/pptx-editor-context';
import type { PptxData } from './definition';
import { createPanesAsSheets } from './primitives/create-panes-as-sheets';
import { createPresentationCollabSession } from './queries/presentation-collab';
import { openCollaborativePresentation } from './queries/presentation-engine';
import { connectPresentationSync } from './queries/presentation-sync';
import { PhoneEditorLayout } from './views/mobile/editor-layout';
import { MobilePptxHeader } from './views/mobile/pptx-header';
import { PptxEditor } from './views/pptx-editor';
import { PptxHeader } from './views/pptx-header';

const PPTX_TABS_ONLY_STORE = createRibbonTabsOnlyStore(
  'pptx-ribbon-tabs-only-v1'
);

function download(bytes: Uint8Array | Blob, name: string, mimeType?: string) {
  const blob =
    bytes instanceof Blob
      ? bytes
      : new Blob([bytes as BlobPart], { type: mimeType ?? PPTX_MIME });
  fireAndForget(downloadFile(blob, name), 'pptx-download');
}

/** Opens a collaborative presentation engine and mounts the editor once ready. */
function PresentationHost(props: {
  documentId: string;
  doc: LoroDoc;
  canEdit: () => boolean;
  fileName: () => string;
  exportPresentation: () => Promise<void>;
  onEngine: (engine: PresentationEngine | undefined) => void;
  collaboration: PresentationCollaboration;
}) {
  const [engine, setEngine] = createSignal<PresentationEngine>();
  const [failure, setFailure] = createSignal<string>();
  const author = useAuthor();
  const userId = useUserId();
  const flow = useFlow();
  const assetAbort = new AbortController();
  let disposed = false;

  const fetchAsset = async (desc: OpcAssetDescriptor): Promise<Uint8Array> => {
    const blob = await fetchOfficeAssetBlob(props.documentId, desc.blob_ref, {
      contentType: desc.content_type,
      signal: assetAbort.signal,
    });
    return new Uint8Array(await blob.arrayBuffer());
  };

  const uploadAsset = async (
    bytes: Uint8Array,
    contentType: string
  ): Promise<OpcAssetDescriptor> => {
    const uploaded = await uploadOfficeAsset(
      props.documentId,
      bytes,
      contentType,
      { signal: assetAbort.signal }
    );
    return {
      blob_ref: uploaded.blobRef,
      sha256: uploaded.sha256,
      content_type: uploaded.contentType,
      byte_len: uploaded.byteLen,
    };
  };

  const assetUrl = (desc: OpcAssetDescriptor) =>
    createOfficeAssetObjectUrl(props.documentId, desc.blob_ref, {
      contentType: desc.content_type,
      signal: assetAbort.signal,
    });

  // Started while the component is created, not in onMount: the hold must be
  // claimed before the phase that mounted this host (`pptx.collab`,
  // `block.publish`) releases the view's flow in its own effect. It lasts
  // until the editor is mounted, so `pptx.first_slide` takes over the flow.
  const open = () =>
    flow.task('pptx.open', async (span: Span) => {
      span.setAttr('document.id', props.documentId);
      span.setAttr('pptx.collaborative', true);
      const e = await openCollaborativePresentation(props.doc, {
        fetchAsset,
        uploadAsset,
        assetUrl,
        onError: (error) => {
          console.error('[pptx] presentation asset error', error);
        },
        parent: span,
      });
      if (disposed) {
        e.close();
        return;
      }
      setEngine(e);
      props.onEngine(e);
    });
  const start = async () => {
    try {
      await open();
    } catch (e) {
      if (!disposed) setFailure(e instanceof Error ? e.message : String(e));
    }
  };
  fireAndForget(start(), 'pptx-editor');
  onCleanup(() => {
    disposed = true;
    assetAbort.abort();
    engine()?.close();
    props.onEngine(undefined);
  });

  const context = (e: PresentationEngine): PptxEditorContext => ({
    engine: e,
    canEdit: props.canEdit,
    fileName: props.fileName,
    download: (bytes, name, mimeType) => download(bytes, name, mimeType),
    exportPresentation: props.exportPresentation,
    notifyError: (message) => toast.failure(message),
    notifyInfo: (message) => toast.success(message),
    notifyWarning: (message) => toast.alert(message),
    collaboration: props.collaboration,
    currentUser: () => ({ name: author() }),
    googleFonts: createGoogleFontSource(),
    ribbonTabsOnly: createRibbonTabsOnlyStorage(PPTX_TABS_ONLY_STORE, userId()),
  });

  return (
    <Switch fallback={<PptxSkeleton />}>
      <Match when={failure()}>
        {(message) => (
          <div class="flex size-full flex-col items-center justify-center gap-3 p-6 text-center text-ink-muted text-sm">
            <span>This presentation could not be opened: {message()}</span>
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                fireAndForget(props.exportPresentation(), 'pptx-download')
              }
            >
              <DownloadSimple class="pointer-events-none size-3 shrink-0 touch:size-6" />
              Download
            </Button>
          </div>
        )}
      </Match>
      <Match when={engine()}>
        {(e) => (
          <PptxEditorProvider context={context(e())}>
            <PptxEditor />
          </PptxEditorProvider>
        )}
      </Match>
    </Switch>
  );
}

const displayName = (userId: string | undefined) =>
  getDisplayName(tryMacroId(userId ?? ''), { emailFallback: 'local-part' }) ||
  'Someone';

/**
 * The presentation as everyone with access edits it live: Format 3 shared
 * maps on the sync service, lazily created/migrated on the server through
 * `office_runtime`.
 */
function CollaborativePresentationHost(props: {
  documentId: string;
  token?: string;
  authorization?: DocumentSyncAuthorization;
  canEdit: () => boolean;
  fileName: () => string;
  exportPresentation: () => Promise<void>;
  onEngine: (engine: PresentationEngine | undefined) => void;
}) {
  const userId = useUserId();
  const session = createPresentationCollabSession({
    documentId: props.documentId,
    userId: userId(),
    canEdit: props.canEdit,
    displayName,
    openDocument: () => openOfficeDocument(props.documentId),
    connect: () =>
      connectPresentationSync(
        props.documentId,
        props.token,
        props.authorization
      ),
  });
  usePending('pptx.collab', () => session.state().t === 'loading');
  return (
    <Switch fallback={<PptxSkeleton />}>
      <Match
        when={(() => {
          const state = session.state();
          return state.t === 'error' ? state.message : undefined;
        })()}
      >
        {(message) => (
          <div
            role="status"
            data-testid="pptx-collab-error"
            class="flex size-full flex-col items-center justify-center gap-3 p-6 text-center text-ink-muted text-sm"
          >
            <span>{message()}</span>
            <Button
              variant="secondary"
              size="sm"
              onClick={() =>
                fireAndForget(props.exportPresentation(), 'pptx-download')
              }
            >
              <DownloadSimple class="pointer-events-none size-3 shrink-0 touch:size-6" />
              Download
            </Button>
          </div>
        )}
      </Match>
      <Match
        when={(() => {
          const state = session.state();
          return state.t === 'ready' ? state.doc : undefined;
        })()}
        keyed
      >
        {(doc) => (
          <PresentationHost
            documentId={props.documentId}
            doc={doc}
            canEdit={props.canEdit}
            fileName={props.fileName}
            exportPresentation={props.exportPresentation}
            onEngine={props.onEngine}
            collaboration={session.collaboration}
          />
        )}
      </Match>
    </Switch>
  );
}

function DownloadOnly(props: { onDownload: () => void }): JSX.Element {
  return (
    <div class="flex size-full flex-col items-center justify-center gap-3 p-6 text-ink-muted text-sm">
      Presentations can't be previewed here yet.
      <Button variant="secondary" size="sm" onClick={props.onDownload}>
        <DownloadSimple class="pointer-events-none size-3 shrink-0 touch:size-6" />
        Download
      </Button>
    </div>
  );
}

export default function PptxBlock(props: { share?: string }) {
  useBlockEntityCommands();
  const documentId = useBlockId();
  const panesAsSheets = createPanesAsSheets();
  const name = useBlockDocumentName('Presentation');
  const downloadName = useBlockDocumentDownloadName();
  const canEdit = useCanEdit();
  const permissions = useGetPermissions();
  const openShare = useShareModal(() => ({
    id: documentId,
    blockAlias: 'pptx',
    itemType: 'document',
    name: name() ?? '',
    userPermissions: permissions(),
    owner: blockMetadataSignal()?.owner,
  }));
  onMount(() => {
    if (props.share === 'true') openShare();
  });

  const data = () => {
    const value = blockDataSignal.get() as
      | (PptxData & { __block?: string })
      | undefined;
    return value?.__block === 'pptx' ? value : undefined;
  };

  const [engine, setEngine] = createSignal<PresentationEngine>();
  const exportPresentation = async () => {
    try {
      await engine()?.idle?.();
      const exported = await downloadOfficeExport(documentId, downloadName(), {
        fileType: 'pptx',
      });
      download(exported.bytes, exported.filename, exported.mimeType);
    } catch {
      toast.failure('Error downloading file');
    }
  };

  return (
    <DocumentBlockContainer loadingFallback={<PptxSkeleton />}>
      <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden">
        <Show
          when={isTouchDevice()}
          fallback={
            <PptxHeader
              documentId={documentId}
              name={name}
              openShare={openShare}
              download={exportPresentation}
            />
          }
        >
          <MobilePptxHeader
            documentId={documentId}
            name={name}
            openShare={openShare}
            download={exportPresentation}
          />
        </Show>
        <div class="min-h-0 flex-1">
          {/*
            Phones, and touch tablets held upright (where a 320px pane
            beside the rail would leave the slide a third of the width),
            show the right-side panes as bottom sheets.
          */}
          <PaneFrameContext.Provider
            value={() => (panesAsSheets() ? SheetPaneFrame : SidePaneFrame)}
          >
            <EditorLayoutContext.Provider
              value={isMobile() ? PhoneEditorLayout : DesktopEditorLayout}
            >
              <Show when={data()} keyed>
                {(d) => (
                  <Show
                    when={d.editor}
                    fallback={
                      <DownloadOnly
                        onDownload={() =>
                          fireAndForget(exportPresentation(), 'pptx-download')
                        }
                      />
                    }
                  >
                    <CollaborativePresentationHost
                      documentId={documentId}
                      token={d.token}
                      authorization={d.authorization}
                      canEdit={canEdit}
                      fileName={downloadName}
                      exportPresentation={exportPresentation}
                      onEngine={setEngine}
                    />
                  </Show>
                )}
              </Show>
            </EditorLayoutContext.Provider>
          </PaneFrameContext.Provider>
        </div>
      </div>
    </DocumentBlockContainer>
  );
}
