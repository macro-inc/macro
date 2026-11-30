import { MacroVideoReview } from '@block-video/macro-video-review';
import {
  getPermissions,
  hasPermissions,
  Permissions,
} from '@core/component/SharePermissions';
import { createFileDownload } from '@core/util/createFileDownload';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import { invalidateDocumentLoadBundle } from '@queries/storage/documentLoad/documentLoadBundle';
import { getFileDocumentBlob } from '@queries/storage/file-document';
import type { JSX } from 'solid-js';
import { FileDetailLayout, FileDetailLoadGate } from '../components/FileDetail';
import { downloadFileOperation } from '../components/file-detail-operations';
import {
  loadVideoDocument,
  type VideoDocumentData,
} from '../queries/video-document';
import { documentDownloadName } from '../util/document-download-name';
import type { FileDetailContext } from '../util/file-detail-context';

export type VideoDetailContext = FileDetailContext<VideoDocumentData>;

export function VideoDetailDocument(props: {
  documentId: string;
  data: VideoDocumentData;
  children?: (context: VideoDetailContext) => JSX.Element;
}) {
  const download = createFileDownload(() => {
    const documentId = props.documentId;
    const metadata = props.data.documentMetadata;
    return {
      id: `${documentId}:${metadata.documentVersionId}`,
      name: documentDownloadName(metadata),
      load: (options) =>
        catchToResult(async () => ({
          blob: await getFileDocumentBlob(
            { documentId, documentVersionId: metadata.documentVersionId },
            options
          ),
        })),
    };
  });
  const can = (permission: Permissions) =>
    hasPermissions(getPermissions(props.data.userAccessLevel), permission);
  const operations = [
    downloadFileOperation(() =>
      fireAndForget(download.start(), 'drive-file-download')
    ),
  ];

  return (
    <FileDetailLayout
      documentId={props.documentId}
      documentMetadata={props.data.documentMetadata}
      userAccessLevel={props.data.userAccessLevel}
      defaultSidePanelOpen
    >
      {props.children?.({
        data: props.data,
        documentMetadata: props.data.documentMetadata,
        userAccessLevel: props.data.userAccessLevel,
        operations,
        download,
      })}
      <MacroVideoReview
        documentId={props.documentId}
        videoUrl={props.data.videoUrl}
        fileType={props.data.documentMetadata.fileType}
        canComment={can(Permissions.CAN_COMMENT)}
        canModerate={can(Permissions.OWNER)}
      />
    </FileDetailLayout>
  );
}

export function VideoDetail(props: {
  documentId: string;
  children?: (context: VideoDetailContext) => JSX.Element;
}) {
  return (
    <FileDetailLoadGate
      recover={invalidateDocumentLoadBundle}
      documentId={props.documentId}
      entityType="video"
      label="video"
      load={loadVideoDocument}
    >
      {(data) => (
        <VideoDetailDocument
          documentId={props.documentId}
          data={data}
          children={props.children}
        />
      )}
    </FileDetailLoadGate>
  );
}
