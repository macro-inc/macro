import { useBlockEntityCommands } from '@app/features/next-soup/actions';
import { SidePanel } from '@components/app/side-panel';
import { blockDataSignalAs, useBlockId, useIsNestedBlock } from '@core/block';
import { DocumentBlockContainer } from '@core/component/DocumentBlockContainer';
import { FileDisplayFailedPanel } from '@core/component/FileDisplayFailedPanel';
import { PreviewUnavailable } from '@core/component/PreviewUnavailable';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createMethodRegistration } from '@core/orchestrator';
import { blockHandleSignal, blockMetadataSignal } from '@core/signal/load';
import {
  useCanComment,
  useCanEdit,
  useIsDocumentOwner,
} from '@core/signal/permissions';
import { useBlockDocumentName } from '@core/util/currentBlockDocumentName';
import { Telemetry } from '@macro-inc/observability';
import { useSearchParams } from '@solidjs/router';
import { ErrorBoundary, Show } from 'solid-js';
import { usePdfDocument } from '../context/pdf-document-context';
import type { PdfBlockData } from '../definition';
import { createPdfRouteTarget } from '../primitives/create-pdf-route-target';
import { type LocationSearchParams, URL_PARAMS } from '../signal/location';
import { MobilePdfHeader } from '../views/mobile/pdf-header';
import { PdfHeader } from '../views/pdf-header';
import {
  PdfDocument,
  PdfDocumentContent,
  type PdfDocumentMethods,
} from './PdfDocument';
import { PdfSidePanelSections } from './sidepanel/PdfSidePanelSections';
import { Tabs } from './Tabs';

export default function BlockPdf() {
  useBlockEntityCommands();
  const documentId = useBlockId();
  const isNested = useIsNestedBlock();
  const target = isNested
    ? () => undefined
    : createPdfRouteTarget(() => documentId);
  const metadata = blockMetadataSignal.get;
  const documentName = useBlockDocumentName('Unknown Filename');
  const canComment = useCanComment();
  const canEdit = useCanEdit();
  const isOwner = useIsDocumentOwner();
  const [searchParams] = useSearchParams();
  const blockHandle = blockHandleSignal.get;
  const data = blockDataSignalAs<PdfBlockData>('pdf');

  const registerMethods = (methods: Partial<PdfDocumentMethods>) =>
    createMethodRegistration(blockHandle, methods);

  return (
    <DocumentBlockContainer fileLabel="PDF">
      <ErrorBoundary
        fallback={(error, reset) => {
          Telemetry.error(error, {
            surface: 'pdf-block',
            'document.id': documentId,
          });
          return (
            <PreviewUnavailable documentId={documentId} entityKind="pdf">
              <FileDisplayFailedPanel label="PDF" onRetry={reset} />
            </PreviewUnavailable>
          );
        }}
      >
        <PdfDocument
          documentId={documentId}
          documentVersionId={metadata()?.documentVersionId}
          documentName={documentName()}
          documentProxy={data()?.documentProxy}
          viewLocation={data()?.viewLocation}
          modificationData={data()?.documentMetadata.modificationData}
          isNested={isNested}
          portalScope="block"
          permissions={{
            canComment: canComment(),
            canEdit: canEdit(),
            isOwner: isOwner(),
          }}
          locationParams={getLocationParams(searchParams)}
          navigationTarget={target()}
          registerMethods={registerMethods}
        >
          <PdfBlockContent />
        </PdfDocument>
      </ErrorBoundary>
    </DocumentBlockContainer>
  );
}

function PdfBlockContent() {
  const pdf = usePdfDocument();

  return (
    <Show when={!pdf.isNested()} fallback={<PdfDocumentContent />}>
      <SidePanel.Layout floating>
        <PdfSidePanelSections />
        <div class="flex size-full min-w-0 flex-col overflow-hidden">
          <Show when={isTouchDevice()} fallback={<PdfHeader />}>
            <MobilePdfHeader />
          </Show>
          <Show when={pdf.tabs.isVisible()}>
            <div class="flex px-2 justify-between min-h-11 items-center gap-2">
              <div class="overflow-x-auto overflow-y-hidden grow customScrollbar w-0">
                <Tabs />
              </div>
            </div>
          </Show>
          <PdfDocumentContent />
        </div>
      </SidePanel.Layout>
    </Show>
  );
}

function getLocationParams(
  params: Partial<Record<string, string | string[] | undefined>>
): LocationSearchParams {
  const value = (key: string) => {
    const param = params[key];
    return Array.isArray(param) ? param[0] : param;
  };
  return {
    annotationId: value(URL_PARAMS.annotationId),
    searchPage: value(URL_PARAMS.searchPage),
    searchSnippet: value(URL_PARAMS.searchSnippet),
    searchRawQuery: value(URL_PARAMS.searchRawQuery),
    highlightTerms: value(URL_PARAMS.searchHighlightTerms),
    pageNumber: value(URL_PARAMS.pageNumber),
    yPos: value(URL_PARAMS.yPos),
    x: value(URL_PARAMS.x),
    width: value(URL_PARAMS.width),
    height: value(URL_PARAMS.height),
  };
}
