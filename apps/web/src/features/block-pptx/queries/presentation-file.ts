/**
 * Reading and writing the stored `.pptx` file of a document. Every save
 * names the version it was based on and is refused when the deck was saved
 * since (by an AI edit or another editor), so it never overwrites them.
 */

import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { fetchBinaryDocumentData } from '@queries/storage/binary-document';
import { waitForDocumentPresignedUrlReady } from '@queries/storage/document-location';
import { fetchBinary } from '@service-storage/util/fetchBinary';
import type {
  PresentationSaveOutcome,
  StoredPresentation,
} from '../context/pptx-editor-context';

export const PPTX_MIME =
  'application/vnd.openxmlformats-officedocument.presentationml.presentation';

const CONFLICT = 'VERSION_CONFLICT';

async function saveErrorHandler(response: Response) {
  if (response.status === 409) {
    const body = (await response.json().catch(() => null)) as {
      latestVersion?: unknown;
    } | null;
    if (typeof body?.latestVersion === 'number')
      return {
        code: CONFLICT,
        message: String(body.latestVersion),
      } as const;
  }
  return {
    code: 'HTTP_ERROR' as const,
    message: `HTTP error! status: ${response.status}`,
  };
}

/**
 * Stores `bytes` as a new version of the document if `expectedVersion` is
 * still the latest one.
 */
export async function savePresentationFile(
  documentId: string,
  bytes: Uint8Array,
  expectedVersion: number
): Promise<PresentationSaveOutcome> {
  const result = await fetchWithToken<{ version: number }, typeof CONFLICT>(
    `${SERVER_HOSTS['document-storage-service']}/documents/${documentId}/presentation/file?expectedVersion=${expectedVersion}`,
    {
      method: 'PUT',
      headers: { 'Content-Type': PPTX_MIME },
      body: new Blob([bytes as BlobPart], { type: PPTX_MIME }),
      errorResponseHandler: saveErrorHandler,
      trace: { expectedStatusCodes: [409] },
    }
  );
  if (result.isOk()) return { saved: result.value.version };
  const conflict = result.error.find((e) => e.code === CONFLICT);
  if (conflict) return { conflict: Number(conflict.message) };
  throw new Error(
    result.error[0]?.message ?? 'The presentation could not be saved.'
  );
}

/** Downloads the latest stored version of a document. */
export async function fetchPresentationFile(
  documentId: string
): Promise<StoredPresentation> {
  const data = await fetchBinaryDocumentData(documentId);
  if (data.isErr()) throw new Error('The presentation could not be loaded.');
  const bytes = await fetchBinary(data.value.blobUrl, 'arraybuffer');
  if (bytes.isErr())
    throw new Error('The presentation could not be downloaded.');
  return {
    bytes: bytes.value,
    version: data.value.documentMetadata.documentVersionId,
  };
}

/** Downloads one stored version of a document. */
export async function fetchPresentationVersion(
  documentId: string,
  version: number
): Promise<ArrayBuffer> {
  const location = await waitForDocumentPresignedUrlReady({
    documentId,
    versionId: version,
  });
  if (location.type !== 'presignedUrl' || !location.presignedUrl)
    throw new Error('An earlier version of the presentation is unavailable.');
  const bytes = await fetchBinary(location.presignedUrl, 'arraybuffer');
  if (bytes.isErr())
    throw new Error('An earlier version of the presentation is unavailable.');
  return bytes.value;
}
