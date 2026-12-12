import { AskMacroButton } from '@app/features/chat/ChatWithAgentButton';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import { t } from '@app/lib/i18n';
import { CanvasDocument } from '@block-canvas/component/CanvasDocument';
import { useDecksOffered } from '@block-canvas/component/use-decks-offered';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { SidePanel } from '@components/app/side-panel';
import {
  getPermissions,
  hasPermissions,
  Permissions,
} from '@core/component/SharePermissions';
import { createFileDownload } from '@core/util/createFileDownload';
import { fireAndForget } from '@core/util/fireAndForget';
import { invalidateDocumentLoadBundle } from '@queries/storage/documentLoad/documentLoadBundle';
import { useSearchParams } from '@solidjs/router';
import { err, ok } from 'neverthrow';
import type { Accessor, JSX } from 'solid-js';
import { FileDetailLayout, FileDetailLoadGate } from '../components/FileDetail';
import { downloadFileOperation } from '../components/file-detail-operations';
import {
  type CanvasDocumentData,
  loadCanvasDocument,
} from '../queries/canvas-document';
import { documentDownloadName } from '../util/document-download-name';
import type { FileDetailContext } from '../util/file-detail-context';

export type CanvasDetailContext = FileDetailContext<CanvasDocumentData>;

function CanvasDetailContent(props: {
  data: CanvasDocumentData;
  children?: (context: CanvasDetailContext) => JSX.Element;
  content: JSX.Element;
  savedFile: Accessor<Blob | undefined>;
}) {
  const analytics = useAnalytics();
  const download = createFileDownload(() => ({
    id: `${props.data.documentMetadata.documentId}:${props.data.documentMetadata.documentVersionId}`,
    name: documentDownloadName(props.data.documentMetadata, 'Unknown Filename'),
    load: async () => {
      const blob = props.savedFile() ?? props.data.file;
      if (!blob)
        return err([
          { code: 'NOT_READY', message: 'Canvas content is still loading.' },
        ]);
      analytics.track('download', { blockType: 'canvas' });
      return ok({ blob });
    },
  }));
  const operations = [
    downloadFileOperation(() =>
      fireAndForget(download.start(), 'drive-file-download')
    ),
  ];

  return (
    <>
      {props.children?.({
        data: props.data,
        documentMetadata: props.data.documentMetadata,
        userAccessLevel: props.data.userAccessLevel,
        operations,
        download,
      })}
      <div class="flex size-full min-h-0 min-w-0 flex-col overflow-hidden">
        {props.content}
      </div>
    </>
  );
}

export function CanvasDetailDocument(props: {
  documentId: string;
  data: CanvasDocumentData;
  children?: (context: CanvasDetailContext) => JSX.Element;
}) {
  const [searchParams] = useSearchParams();
  const decksOffered = useDecksOffered();
  const canEdit = () =>
    hasPermissions(
      getPermissions(props.data.userAccessLevel),
      Permissions.CAN_EDIT
    );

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
              fileType: 'canvas',
            }}
          />
        </HeaderActionGroup>
      </SidePanel.HeaderActions>
      <CanvasDocument
        documentId={props.documentId}
        file={props.data.file}
        shared={props.data.shared}
        canEdit={canEdit()}
        decks={decksOffered()}
        locationParams={searchParams}
      >
        {(content, state) => (
          <CanvasDetailContent
            data={props.data}
            children={props.children}
            content={content}
            savedFile={state.savedFile}
          />
        )}
      </CanvasDocument>
    </FileDetailLayout>
  );
}

export function CanvasDetail(props: {
  documentId: string;
  children?: (context: CanvasDetailContext) => JSX.Element;
}) {
  return (
    <FileDetailLoadGate
      recover={invalidateDocumentLoadBundle}
      documentId={props.documentId}
      entityType="canvas"
      kind="canvas"
      load={loadCanvasDocument}
    >
      {(data) => (
        <CanvasDetailDocument
          documentId={props.documentId}
          data={data}
          children={props.children}
        />
      )}
    </FileDetailLoadGate>
  );
}
