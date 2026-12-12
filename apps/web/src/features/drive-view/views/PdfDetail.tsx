import { AskMacroButton } from '@app/features/chat/ChatWithAgentButton';
import { t } from '@app/lib/i18n';
import {
  PdfDocument,
  PdfDocumentContent,
} from '@block-pdf/component/PdfDocument';
import {
  PdfTabsToggle,
  PdfToolbarControls,
} from '@block-pdf/component/PdfSplitToolbar';
import { Tabs } from '@block-pdf/component/Tabs';
import { usePdfDocument } from '@block-pdf/context/pdf-document-context';
import { createPdfRouteTarget } from '@block-pdf/primitives/create-pdf-route-target';
import {
  type LocationSearchParams,
  URL_PARAMS,
} from '@block-pdf/signal/location';
import { useHasModificationData } from '@block-pdf/signal/save';
import { useHasComments } from '@block-pdf/store/comments/commentStore';
import {
  downloadDocxDocument,
  downloadPdfDocument,
  printPdfDocument,
} from '@block-pdf/util/pdf-file-actions';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { SidePanel } from '@components/app/side-panel';
import type { FileOperation } from '@components/app/split-layout/components/SplitFileMenu';
import { useIsAuthenticated } from '@core/auth';
import {
  getPermissions,
  hasPermissions,
  Permissions,
} from '@core/component/SharePermissions';
import { toast } from '@core/component/Toast/Toast';
import { openLoginModal } from '@core/component/TopBar/LoginButton';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import DownloadIcon from '@icon/system/regular/download-simple.svg';
import Printer from '@icon/system/regular/printer.svg';
import { Telemetry } from '@macro-inc/observability';
import { invalidateDocumentLoadBundle } from '@queries/storage/documentLoad/documentLoadBundle';
import { useSearchParams } from '@solidjs/router';
import type { JSX } from 'solid-js';
import { Show } from 'solid-js';
import { FileDetailLayout, FileDetailLoadGate } from '../components/FileDetail';
import { PdfDetailFrame } from '../components/pdf-detail-frame';
import { loadPdfDocument, type PdfDocumentData } from '../queries/pdf-document';
import type { FileDetailContext } from '../util/file-detail-context';

export type PdfDetailContext = FileDetailContext<PdfDocumentData>;

function PdfDetailContent(props: {
  data: PdfDocumentData;
  children?: (context: PdfDetailContext) => JSX.Element;
}) {
  const isAuth = useIsAuthenticated();
  const pdf = usePdfDocument();
  const hasModificationData = useHasModificationData();
  const hasComments = useHasComments();
  const fileName =
    props.data.documentMetadata.documentName ?? 'Unknown Filename';
  const auth = () => ({
    isAuthenticated: !!isAuth(),
    openLogin: openLoginModal,
  });
  const download = async () => {
    try {
      await downloadPdfDocument({
        ...auth(),
        documentProxy: pdf.documentProxy(),
        hasModifications: hasModificationData(),
        hasComments: hasComments(),
        documentId: pdf.documentId(),
        fileName,
      });
    } catch (error) {
      Telemetry.error(error, { surface: 'pdf-file-actions' });
      toast.failure(t('entityActions.downloadFailed'));
    }
  };
  const operations: FileOperation[] = [
    {
      get label() {
        return t('entityActions.print');
      },
      icon: Printer,
      action: () => {
        fireAndForget(
          printPdfDocument({
            ...auth(),
            documentProxy: pdf.documentProxy(),
          }),
          'pdf-file-actions'
        );
      },
    },
    {
      group: 'file',
      get label() {
        return t('entityActions.download');
      },
      icon: DownloadIcon,
      action: () => {
        fireAndForget(download(), 'pdf-file-actions');
      },
    },
    ...(props.data.documentMetadata.fileType === 'docx'
      ? [
          {
            group: 'file' as const,
            get label() {
              return t('entityActions.downloadAsDocx');
            },
            icon: DownloadIcon,
            action: () => {
              fireAndForget(
                downloadDocxDocument({
                  ...auth(),
                  documentId: pdf.documentId(),
                  fileName,
                }),
                'pdf-file-actions'
              );
            },
          },
        ]
      : []),
  ];

  return (
    <>
      {props.children?.({
        data: props.data,
        documentMetadata: props.data.documentMetadata,
        userAccessLevel: props.data.userAccessLevel,
        operations,
      })}
      <PdfDetailFrame
        showToolbar={!!pdf.documentProxy()}
        toolbar={
          <>
            <PdfToolbarControls />
            <div class="ml-auto">
              <PdfTabsToggle />
            </div>
          </>
        }
      >
        <Show when={pdf.tabs.isVisible()}>
          <div class="flex min-h-11 items-center justify-between gap-2 px-2">
            <div class="customScrollbar w-0 grow overflow-x-auto overflow-y-hidden">
              <Tabs />
            </div>
          </div>
        </Show>
        <PdfDocumentContent />
      </PdfDetailFrame>
    </>
  );
}

export function PdfDetailDocument(props: {
  documentId: string;
  data: PdfDocumentData;
  children?: (context: PdfDetailContext) => JSX.Element;
}) {
  const [searchParams] = useSearchParams();
  const target = createPdfRouteTarget(() => props.documentId);
  const permissions = () => getPermissions(props.data.userAccessLevel);

  return (
    <FileDetailLayout
      documentId={props.documentId}
      documentMetadata={props.data.documentMetadata}
      userAccessLevel={props.data.userAccessLevel}
    >
      <SidePanel.HeaderActions>
        <HeaderActionGroup label={t('drive.fileActionsLabel')}>
          <AskMacroButton
            grouped
            entity={{
              type: 'document',
              id: props.documentId,
              name:
                props.data.documentMetadata.documentName ?? 'Unknown Filename',
              fileType: 'pdf',
            }}
          />
        </HeaderActionGroup>
      </SidePanel.HeaderActions>
      <PdfDocument
        documentId={props.documentId}
        documentVersionId={props.data.documentMetadata.documentVersionId}
        documentName={
          props.data.documentMetadata.documentName ?? 'Unknown Filename'
        }
        documentProxy={props.data.documentProxy}
        viewLocation={props.data.viewLocation}
        modificationData={props.data.documentMetadata.modificationData}
        portalScope="split"
        permissions={{
          canComment: hasPermissions(permissions(), Permissions.CAN_COMMENT),
          canEdit: hasPermissions(permissions(), Permissions.CAN_EDIT),
          isOwner: props.data.userAccessLevel === 'owner',
        }}
        commentPresentation={isTouchDevice() ? 'drawer' : 'margin'}
        locationParams={getLocationParams(searchParams)}
        navigationTarget={target()}
      >
        <PdfDetailContent data={props.data} children={props.children} />
      </PdfDocument>
    </FileDetailLayout>
  );
}

export function PdfDetail(props: {
  documentId: string;
  /** Off where the host already counted the open, as a block showing it does. */
  recordsOpen?: boolean;
  children?: (context: PdfDetailContext) => JSX.Element;
}) {
  return (
    <FileDetailLoadGate
      recover={invalidateDocumentLoadBundle}
      documentId={props.documentId}
      entityType="pdf"
      kind="pdf"
      offersDownload
      load={loadPdfDocument}
      recordsOpen={props.recordsOpen}
      discard={(data) =>
        fireAndForget(data.documentProxy.destroy(), 'drive-pdf-discard')
      }
    >
      {(data) => (
        <PdfDetailDocument
          documentId={props.documentId}
          data={data}
          children={props.children}
        />
      )}
    </FileDetailLoadGate>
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
