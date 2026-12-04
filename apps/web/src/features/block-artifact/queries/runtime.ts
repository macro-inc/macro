/**
 * The runtime's calls to the storage service: a page's credential and the
 * viewer's consent. Never cached by a query: a credential lasts minutes and
 * the session renews it.
 */

import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import type { ArtifactCredential } from '@service-storage/artifacts';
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

/**
 * Record the viewer's consent to the page acting as them, and using `apps`
 * of theirs: the connected apps the version calls, as Macro's dialog named
 * them.
 */
export async function grantArtifactConsent(
  documentId: string,
  apps: readonly string[]
) {
  return await throwOnErr(() =>
    storageServiceClient.artifacts.grantConsent(documentId, [...apps])
  );
}
