/**
 * The pptx block: app chrome (header, file menu, sharing) around the
 * presentation editor, wired to the worker engine and document storage.
 */

import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import type { PersistenceStorage } from '@app/lib/persistence';
import { useFlow, usePending } from '@app/observability/flow';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { toast } from '@core/component/Toast/Toast';
import { useShareModal } from '@core/component/TopBar/shareModal';
import {
  isFeatureEnabled,
  officeCrdtPptxText,
} from '@core/constant/featureFlags';
import { useAuthor, useUserId } from '@core/context/user';
import { createGoogleFontSource } from '@core/fonts/google-source';
import { blockDataSignal } from '@core/internal/BlockLoader';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { watchPresentationChanges } from '@core/pptx-engine/changes';
import { blockMetadataSignal } from '@core/signal/load';
import { useCanEdit, useGetPermissions } from '@core/signal/permissions';
import { getDisplayName, tryMacroId } from '@core/user';
import {
  useBlockDocumentDownloadName,
  useBlockDocumentName,
} from '@core/util/currentBlockDocumentName';
import { fireAndForget } from '@core/util/fireAndForget';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { downloadFile } from '@filesystem/download';
import DownloadSimple from '@icon/system/regular/download-simple.svg';
import type { Span } from '@macro-inc/observability';
import { Button } from '@ui/components/Button';
import { LoroDoc } from 'loro-crdt';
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
import { PaneFrameContext, SidePaneFrame } from './components/pane-controls';
import { PptxSkeleton } from './components/pptx-skeleton';
import {
  type PptxEditorContext,
  PptxEditorProvider,
  type PresentationCollaboration,
  type PresentationEngine,
  type StoredPresentation,
} from './context/pptx-editor-context';
import type { PptxData } from './definition';
import { createPanesAsSheets } from './primitives/create-panes-as-sheets';
import { createPresentationCollabSession } from './queries/presentation-collab';
import {
  buildPresentationSeed,
  openCollaborativePresentation,
  openWorkerPresentation,
} from './queries/presentation-engine';
import {
  fetchPresentationFile,
  fetchPresentationVersion,
  PPTX_MIME,
  savePresentationFile,
} from './queries/presentation-file';
import {
  connectPresentationSync,
  initializePresentationSync,
  presentationSyncExists,
} from './queries/presentation-sync';
import { PhoneEditorLayout } from './views/mobile/editor-layout';
import { SheetPaneFrame } from './views/mobile/pane-sheet';
import { MobilePptxHeader } from './views/mobile/pptx-header';
import { PptxEditor } from './views/pptx-editor';
import { PptxHeader } from './views/pptx-header';

/** Every save stores the whole file as a new version, so big decks save less often. */
const LARGE_DECK_BYTES = 5 * 1024 * 1024;
const LARGE_DECK_AUTOSAVE_MS = 5000;

function download(bytes: Uint8Array | Blob, name: string, mimeType?: string) {
  const blob =
    bytes instanceof Blob
      ? bytes
      : new Blob([bytes as BlobPart], { type: mimeType ?? PPTX_MIME });
  fireAndForget(downloadFile(blob, name), 'pptx-download');
}

const RIBBON_TABS_ONLY = createUserScopedStorage('pptx-ribbon-tabs-only-v1');

/** Remembers, per person on this device, whether the ribbon shows tabs only. */
function ribbonTabsOnlyStorage(
  userId: string | undefined
): PersistenceStorage<boolean> | undefined {
  if (!userId) return undefined;
  return {
    restore: () => {
      const stored = RIBBON_TABS_ONLY.read(userId);
      return stored === null ? undefined : stored === 'true';
    },
    write: (on) => RIBBON_TABS_ONLY.write(userId, String(on)),
  };
}

/** Opens a presentation engine and mounts the editor once ready. */
function PresentationHost(props: {
  documentId: string;
  /** The latest stored version, as loaded. */
  stored: StoredPresentation;
  canEdit: () => boolean;
  fileName: () => string;
  onEngine: (engine: PresentationEngine | undefined) => void;
  /** Opens the engine, traced under `span`; the stored file by default. */
  open?: (span: Span) => Promise<PresentationEngine>;
  collaboration?: PresentationCollaboration;
}) {
  const [engine, setEngine] = createSignal<PresentationEngine>();
  const [failure, setFailure] = createSignal<string>();
  const author = useAuthor();
  const userId = useUserId();
  const flow = useFlow();
  let disposed = false;
  // Started while the component is created, not in onMount: the hold must be
  // claimed before the phase that mounted this host (`pptx.collab`,
  // `block.publish`) releases the view's flow in its own effect. It lasts
  // until the editor is mounted, so `pptx.first_slide` takes over the flow.
  const open = () =>
    flow.task('pptx.open', async (span) => {
      span.setAttr('document.id', props.documentId);
      span.setAttr('pptx.bytes', props.stored.bytes.byteLength);
      span.setAttr('pptx.collaborative', props.collaboration !== undefined);
      // A copy is transferred, so a remount can open the original again.
      const e = await (props.open?.(span) ??
        openWorkerPresentation(props.stored.bytes.slice(0), span));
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
      setFailure(e instanceof Error ? e.message : String(e));
    }
  };
  fireAndForget(start(), 'pptx-editor');
  onCleanup(() => {
    disposed = true;
    engine()?.close();
    props.onEngine(undefined);
  });

  const context = (e: PresentationEngine): PptxEditorContext => ({
    engine: e,
    persist: (bytes, expectedVersion) =>
      savePresentationFile(props.documentId, bytes, expectedVersion),
    storedVersion: props.stored.version,
    canEdit: props.canEdit,
    fileName: props.fileName,
    download: (bytes, name, mimeType) => download(bytes, name, mimeType),
    notifyError: (message) => toast.failure(message),
    notifyInfo: (message) => toast.success(message),
    notifyWarning: (message) => toast.alert(message),
    watchStoredFile: (onChange) =>
      watchPresentationChanges(props.documentId, onChange),
    fetchLatest: () => fetchPresentationFile(props.documentId),
    autosaveDelay:
      props.stored.bytes.byteLength > LARGE_DECK_BYTES
        ? LARGE_DECK_AUTOSAVE_MS
        : undefined,
    collaboration: props.collaboration,
    currentUser: () => ({ name: author() }),
    googleFonts: createGoogleFontSource(),
    ribbonTabsOnly: ribbonTabsOnlyStorage(userId()),
  });

  return (
    <Switch fallback={<PptxSkeleton />}>
      <Match when={failure()}>
        {(message) => (
          <div class="flex size-full items-center justify-center p-6 text-center text-ink-muted text-sm">
            This presentation could not be opened: {message()}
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
 * The presentation as everyone with access edits it live: shared maps on the
 * sync service, seeded from the stored file the first time an editor opens
 * it. Viewers before that, and sessions that can't reach the sync service,
 * get the stored file (read-only when live editing is unavailable).
 */
function CollaborativePresentationHost(props: {
  documentId: string;
  stored: StoredPresentation;
  canEdit: () => boolean;
  fileName: () => string;
  onEngine: (engine: PresentationEngine | undefined) => void;
}) {
  const userId = useUserId();
  const session = createPresentationCollabSession({
    documentId: props.documentId,
    userId: userId(),
    canEdit: props.canEdit,
    displayName,
    exists: () => presentationSyncExists(props.documentId),
    buildSeed: () =>
      buildPresentationSeed(
        { bytes: props.stored.bytes.slice(0), version: props.stored.version },
        () => new LoroDoc(),
        // Read when the room is seeded, so a flag change applies to the
        // next new presentation.
        isFeatureEnabled(officeCrdtPptxText) ? 2 : 1
      ),
    initialize: (snapshot) =>
      initializePresentationSync(props.documentId, snapshot),
    connect: () => connectPresentationSync(props.documentId),
  });
  usePending('pptx.collab', () => session.state().t === 'loading');
  return (
    <Switch fallback={<PptxSkeleton />}>
      <Match when={session.state().t === 'unshared'}>
        <PresentationHost {...props} canEdit={() => false} />
      </Match>
      <Match
        when={(() => {
          const state = session.state();
          return state.t === 'error' ? state.message : undefined;
        })()}
      >
        {(message) => (
          // Live editing is unavailable: the stored file, read-only, says why.
          <div class="flex size-full flex-col">
            <div
              role="status"
              data-testid="pptx-collab-error"
              class="shrink-0 border-edge-muted border-b bg-panel px-4 py-2 text-ink-muted text-sm"
            >
              {message()}
            </div>
            <div class="min-h-0 flex-1">
              <PresentationHost {...props} canEdit={() => false} />
            </div>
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
            {...props}
            open={(span) =>
              openCollaborativePresentation(doc, {
                stored: {
                  bytes: props.stored.bytes.slice(0),
                  version: props.stored.version,
                },
                fetchVersion: (version) =>
                  fetchPresentationVersion(props.documentId, version),
                onCatchUpFailed: (error) => {
                  console.error(
                    '[pptx] changes stored elsewhere could not be brought in',
                    error
                  );
                  toast.failure(
                    'Changes made to this presentation elsewhere could not be loaded.'
                  );
                },
                parent: span,
                // Existing format-1 presentations move to format 2 with the
                // flag on, by an editor alone in them.
                upgrade: async () =>
                  isFeatureEnabled(officeCrdtPptxText) &&
                  (await session.mayRewrite()),
              })
            }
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
        <DownloadSimple class="size-3 touch:size-6 shrink-0 pointer-events-none" />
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
  const downloadCurrent = async () => {
    try {
      const e = engine();
      if (e) {
        download(await e.save(), downloadName());
        return;
      }
      const url = data()?.blobUrl;
      if (!url) return;
      const response = await fetch(url);
      download(await response.blob(), downloadName());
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
              download={downloadCurrent}
            />
          }
        >
          <MobilePptxHeader
            documentId={documentId}
            name={name}
            openShare={openShare}
            download={downloadCurrent}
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
                    when={d.bytes}
                    fallback={
                      <DownloadOnly
                        onDownload={() =>
                          fireAndForget(downloadCurrent(), 'pptx-download')
                        }
                      />
                    }
                  >
                    {(bytes) => (
                      <CollaborativePresentationHost
                        documentId={documentId}
                        stored={{
                          bytes: bytes(),
                          version: d.documentMetadata.documentVersionId,
                        }}
                        canEdit={canEdit}
                        fileName={downloadName}
                        onEngine={setEngine}
                      />
                    )}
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
