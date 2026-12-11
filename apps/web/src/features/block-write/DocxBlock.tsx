import { t } from '@app/lib/i18n';
import { createSearchParams } from '@app/lib/split-router';
import { useBlockId } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { toast } from '@core/component/Toast/Toast';
import { useShareModal } from '@core/component/TopBar/shareModal';
import { useUserId } from '@core/context/user';
import { blockDataSignal } from '@core/internal/BlockLoader';
import { EntityDiscussion } from '@core/messages/EntityDiscussion';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { blockMetadataSignal } from '@core/signal/load';
import {
  useCanComment,
  useCanEdit,
  useGetPermissions,
  useIsDocumentOwner,
} from '@core/signal/permissions';
import { getDisplayName, tryMacroId } from '@core/user';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { fireAndForget } from '@core/util/fireAndForget';
import { lazyNamed } from '@core/util/lazyNamed';
import { useMessageRootsQuery } from '@queries/messages/document-messages';
import {
  createMemo,
  Match,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from 'solid-js';
import { PdfSkeleton } from '../block-pdf/component/PdfSkeleton';
import { DocxSkeleton } from './components/DocxSkeleton';
import type { DocxBlockData } from './definition';
import {
  createDocxDownload,
  type DocxDownloadFailure,
} from './primitives/create-docx-download';
import {
  buildDocxSeed,
  connectDocxSync,
  docxSyncExists,
  fetchOriginalDocx,
  initializeDocxSync,
} from './queries/docx-document';
import { createDocxSession } from './queries/docx-session';
import { DocxCommentMargin, DocxDetachedComments } from './views/DocxComments';
import { DocxEditorView } from './views/DocxEditorView';
import { DocxHeader } from './views/docx-header';
import { MobileDocxHeader } from './views/mobile/docx-header';
import { wordDetailSearch, wordSearchHit } from './word-route';

const DOWNLOAD_FAILURE_SUBTEXT = {
  unavailable: 'common.previewOriginalUnavailable',
  processing: 'entityActions.downloadStillProcessing',
  failed: 'entityActions.downloadFailedTryAgain',
} as const satisfies Record<DocxDownloadFailure, string>;

// PDF.js and its viewer load only for a file the editor can't read.
const PdfDetail = lazyNamed(
  () => import('@app/features/drive-view/views/PdfDetail'),
  'PdfDetail'
);

function displayName(userId: string | undefined) {
  return getDisplayName(tryMacroId(userId ?? ''), {
    emailFallback: 'local-part',
  });
}

/** Production composition of the collaborative DOCX editor. */
export default function DocxBlock(props: { share?: string }) {
  const documentId = useBlockId();
  const [wordSearch] = createSearchParams(wordDetailSearch);
  const searchHit = createMemo(
    () => wordSearchHit(wordSearch, documentId),
    undefined,
    {
      equals: (a, b) =>
        a?.seek === b?.seek &&
        a?.blockId === b?.blockId &&
        a?.query === b?.query,
    }
  );
  const name = useBlockDocumentName('Document');
  const canEdit = useCanEdit();
  const canComment = useCanComment();
  const isOwner = useIsDocumentOwner();
  const userId = useUserId();
  const permissions = useGetPermissions();
  const openShare = useShareModal(() => ({
    id: documentId,
    blockAlias: 'write',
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
      | (DocxBlockData & { __block?: string })
      | undefined;
    return value?.__block === 'write' && 'documentMetadata' in value
      ? value
      : undefined;
  };
  const fileName = () => {
    const base = name() || 'Document';
    return /\.docx$/i.test(base) ? base : `${base}.docx`;
  };
  const parent = () => ({ type: 'document' as const, id: documentId });
  const roots = useMessageRootsQuery(parent);
  // Gated: reading a pending query's data would suspend and blank the editor.
  const rootThreads = () => (roots.isSuccess ? (roots.data ?? []) : []);
  const reportError = (error: unknown) => {
    console.error('DOCX editor error', error);
    toast.failure(
      error instanceof Error ? error.message : 'Something went wrong'
    );
  };
  const docxDownload = createDocxDownload({
    documentId,
    fileName,
    onFailure: (failure) =>
      toast.failure(t('entityActions.downloadFailed'), {
        subtext: t(DOWNLOAD_FAILURE_SUBTEXT[failure]),
      }),
  });

  return (
    <DocumentBlockContainer
      loadingFallback={<DocxSkeleton ribbon={!isMobile()} />}
    >
      {/* On touch the header floats over the pane, so every state starts below it. */}
      <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden touch:pt-(--mobile-content-inset-top)">
        <Show
          when={isTouchDevice()}
          fallback={
            <DocxHeader
              documentId={documentId}
              name={name}
              openShare={openShare}
              download={docxDownload.download}
            />
          }
        >
          <MobileDocxHeader
            documentId={documentId}
            name={name}
            openShare={openShare}
            download={docxDownload.download}
          />
        </Show>
        <Show when={data()} keyed>
          {(loaded) => {
            const session = createDocxSession({
              documentId,
              userId: userId(),
              canEdit,
              canComment,
              exists: () => docxSyncExists(documentId),
              fetchOriginal: () => fetchOriginalDocx(documentId),
              buildSeed: buildDocxSeed,
              initialize: (snapshot) =>
                initializeDocxSync(documentId, snapshot),
              connect: () =>
                connectDocxSync(documentId, loaded.token, loaded.authorization),
            });
            const state = session.state;
            // Remount the editor only when the collaborative document is replaced.
            const target = createMemo(
              () => {
                const current = state();
                if (current.t === 'ready')
                  return { doc: current.doc, original: undefined };
                if (current.t === 'original')
                  return { doc: null, original: current.bytes };
                return undefined;
              },
              undefined,
              {
                equals: (a, b) =>
                  a?.doc === b?.doc && a?.original === b?.original,
              }
            );
            return (
              <Switch>
                <Match when={state().t === 'not-word'}>
                  {/* The pane already clears the header; the PDF viewer would pad for it again. */}
                  <div class="relative min-h-0 flex-1 touch:[--mobile-content-inset-top:0px]">
                    <Suspense fallback={<PdfSkeleton />}>
                      <PdfDetail documentId={documentId} recordsOpen={false} />
                    </Suspense>
                  </div>
                </Match>
                <Match when={state().t === 'error'}>
                  <div class="p-6 text-sm text-failure">
                    {(() => {
                      const current = state();
                      return current.t === 'error'
                        ? current.message
                        : 'The document editor could not be loaded.';
                    })()}
                  </div>
                </Match>
                <Match when={!target()}>
                  <DocxSkeleton ribbon={!isMobile()} />
                </Match>
                <Match when={target()} keyed>
                  {({ doc, original }) => {
                    onCleanup(() => docxDownload.setEditor(undefined));
                    return (
                      <DocxEditorView
                        commands={isMobile() ? 'phone' : 'ribbon'}
                        doc={doc}
                        original={original}
                        canEdit={!!doc && canEdit()}
                        canComment={() => !!doc && canComment()}
                        fileName={fileName()}
                        peers={session.peers}
                        displayName={displayName}
                        author={displayName(userId())}
                        documentId={documentId}
                        searchHit={searchHit}
                        onSelection={session.setSelection}
                        commentRoots={doc ? rootThreads : undefined}
                        margin={(context) => (
                          <DocxCommentMargin
                            documentId={documentId}
                            comments={context.comments}
                            geometry={context.geometry}
                            selectionTop={context.selectionTop}
                            canComment={() => !!doc && canComment()}
                            isOwner={isOwner}
                            userId={userId}
                          />
                        )}
                        footer={(comments) => (
                          <>
                            <DocxDetachedComments
                              documentId={documentId}
                              threads={comments.detached()}
                              canComment={canComment}
                              isOwner={isOwner}
                            />
                            <EntityDiscussion
                              parent={parent()}
                              canWrite={canComment()}
                              canModerate={isOwner()}
                              link={{ type: 'write', id: documentId }}
                              label="Discussion"
                            />
                          </>
                        )}
                        onDownload={(bytes) =>
                          fireAndForget(
                            docxDownload.save(bytes),
                            'docx-download'
                          )
                        }
                        onError={reportError}
                        onReady={docxDownload.setEditor}
                      />
                    );
                  }}
                </Match>
              </Switch>
            );
          }}
        </Show>
      </div>
    </DocumentBlockContainer>
  );
}
