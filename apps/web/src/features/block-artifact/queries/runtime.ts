/**
 * The runtime's calls to the storage service: a page's credential, the
 * viewer's consent, and a preview's shared reads. Never cached by a query: a
 * credential lasts minutes and the session renews it, and a shared read's
 * answer is the page's to keep.
 */

import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import type {
  ArtifactCredential,
  ServedSharedReadError,
} from '@service-storage/artifacts';
import { storageServiceClient } from '@service-storage/client';
import { LINK_ONLY } from '../bridge/session';

/**
 * A credential for the frame, or `LINK_ONLY` when the server refuses one
 * because only the artifact's link lets the person in from outside its
 * owner's organization: the page then gets the visitor's view.
 */
export async function fetchArtifactCredential(
  documentId: string
): Promise<ArtifactCredential | typeof LINK_ONLY> {
  try {
    return await throwOnErr(() =>
      storageServiceClient.artifacts.credential(documentId)
    );
  } catch (error) {
    if (thrownResultErrorHasCode(error, 'FORBIDDEN')) return LINK_ONLY;
    throw error;
  }
}

/** Record the viewer's consent to the page acting as them. */
export async function grantArtifactConsent(documentId: string) {
  return await throwOnErr(() =>
    storageServiceClient.artifacts.grantConsent(documentId)
  );
}

/** What a shared read's refusal reaches the page as, by its error code. */
function refusedStatus(error: Partial<ServedSharedReadError> | undefined) {
  if (error?.status !== undefined) return error.status;
  if (error?.code === 'UNAUTHORIZED') return 401;
  return 503;
}

/**
 * A preview's shared read: the stored answer through the person's own
 * session, as the HTTP answer the bridge hands the page, with the service's
 * refusal code in the body as the service sent it.
 */
export async function fetchPreviewSharedRead(
  documentId: string,
  name: string
): Promise<Response> {
  const result = await storageServiceClient.artifacts.servedSharedRead(
    documentId,
    name
  );
  const json = { 'content-type': 'application/json' };
  if (result.isOk()) {
    return new Response(JSON.stringify(result.value), { headers: json });
  }
  const error = result.error[0] as Partial<ServedSharedReadError> | undefined;
  const body = error?.refusal ? JSON.stringify({ code: error.refusal }) : null;
  return new Response(body, { status: refusedStatus(error), headers: json });
}
