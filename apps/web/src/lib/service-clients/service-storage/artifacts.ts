import { statusError } from '@core/util/safeFetch';
import type { dssFetch } from './client';
import { errorBody } from './databases';
import type { ApproveSharedReadRequest } from './generated/schemas/approveSharedReadRequest';
import type { ArtifactConsentResponse } from './generated/schemas/artifactConsentResponse';
import type { ArtifactConsentStateResponse } from './generated/schemas/artifactConsentStateResponse';
import type { ArtifactCredentialResponse } from './generated/schemas/artifactCredentialResponse';
import type { ArtifactRailPinResponse } from './generated/schemas/artifactRailPinResponse';
import type { ArtifactRailPinsResponse } from './generated/schemas/artifactRailPinsResponse';
import type { ArtifactResponse } from './generated/schemas/artifactResponse';
import type { ArtifactVersionResponse } from './generated/schemas/artifactVersionResponse';
import type { ArtifactVersionsResponse } from './generated/schemas/artifactVersionsResponse';
import type { ArtifactViewResponse } from './generated/schemas/artifactViewResponse';
import type { ExposingArtifactsResponse } from './generated/schemas/exposingArtifactsResponse';
import type { RestoreArtifactVersionRequest } from './generated/schemas/restoreArtifactVersionRequest';
import type { SharedReadPreviewResponse } from './generated/schemas/sharedReadPreviewResponse';
import type { SharedReadResponse } from './generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from './generated/schemas/sharedReadsResponse';
import type { ViewArtifactRequest } from './generated/schemas/viewArtifactRequest';

/**
 * The message a shared read's preview, approval or refresh fails with when
 * the query's answer is more than a shared read holds.
 */
export const SHARED_READ_TOO_LARGE = 'shared_read_too_large';

/** A shared read's owner routes say when its answer is too large to share. */
async function sharedReadError(response: Response) {
  const fallback = statusError(response.status);
  if (response.status !== 422) return fallback;
  const { body } = await errorBody(response);
  const tooLarge =
    typeof body === 'object' &&
    body !== null &&
    'code' in body &&
    body.code === 'answer_too_large';
  return tooLarge ? { ...fallback, message: SHARED_READ_TOO_LARGE } : fallback;
}

/** The viewer's level on an artifact, as its page sees it. */
export type { ArtifactViewerLevel } from './generated/schemas/artifactViewerLevel';

/** A viewer's consent to a page acting as them. */
export type ArtifactConsent = ArtifactConsentResponse;

/**
 * What Macro's frame holds to run a viewer's requests from a page. The token
 * stays in the app: it is never given to the page.
 */
export type ArtifactCredential = ArtifactCredentialResponse;

/** An artifact on the person's sidebar rail. */
export type ArtifactRailPin = ArtifactRailPinResponse;

/** The `/artifacts` routes the web app's artifact block uses. */
export function createArtifactsClient(fetch: typeof dssFetch) {
  const base = (documentId: string) =>
    `/artifacts/${encodeURIComponent(documentId)}`;
  const read = (documentId: string, name: string) =>
    `${base(documentId)}/shared/${encodeURIComponent(name)}`;
  return {
    /** The artifact and the version it serves. */
    async get(documentId: string) {
      return await fetch<ArtifactResponse>(base(documentId));
    },
    /** The artifact's versions, newest first. */
    async versions(documentId: string) {
      return await fetch<ArtifactVersionsResponse>(
        `${base(documentId)}/versions`
      );
    },
    /** A frame URL and content token for one version and scene. */
    async view(documentId: string, request: ViewArtifactRequest) {
      return await fetch<ArtifactViewResponse>(`${base(documentId)}/view`, {
        method: 'POST',
        body: JSON.stringify(request),
      });
    },
    /** A short-lived credential for the frame to run the page's requests. */
    async credential(documentId: string) {
      return await fetch<ArtifactCredential>(`${base(documentId)}/credential`, {
        method: 'POST',
      });
    },
    /** The viewer's consent to the page acting as them. */
    async consent(documentId: string) {
      return await fetch<ArtifactConsentStateResponse>(
        `${base(documentId)}/consent`
      );
    },
    /** Let the page act as the viewer. */
    async grantConsent(documentId: string) {
      return await fetch<ArtifactConsent>(`${base(documentId)}/consent`, {
        method: 'POST',
      });
    },
    /** Withdraw the viewer's consent. */
    async revokeConsent(documentId: string) {
      return await fetch(`${base(documentId)}/consent`, {
        method: 'DELETE',
      });
    },
    /** The artifacts on the person's rail that they can still open. */
    async pins() {
      return await fetch<ArtifactRailPinsResponse>('/artifacts/pins');
    },
    /** Pin an artifact to the person's rail. */
    async pin(documentId: string) {
      return await fetch(`${base(documentId)}/pin`, { method: 'PUT' });
    },
    /** Remove an artifact from the person's rail. */
    async unpin(documentId: string) {
      return await fetch(`${base(documentId)}/pin`, {
        method: 'DELETE',
      });
    },
    /** Save `version` again as the newest version. */
    async restore(
      documentId: string,
      version: number,
      request: RestoreArtifactVersionRequest
    ) {
      return await fetch<ArtifactVersionResponse>(
        `${base(documentId)}/versions/${version}/restore`,
        { method: 'POST', body: JSON.stringify(request) }
      );
    },
    /** Every read the artifact declares or shares, for its Access tab. */
    async sharedReads(documentId: string) {
      return await fetch<SharedReadsResponse>(`${base(documentId)}/shared`);
    },
    /** What approving a read would share, and who gains it. Owner only. */
    async previewSharedRead(documentId: string, name: string) {
      return await fetch<SharedReadPreviewResponse>(
        `${read(documentId, name)}/preview`,
        { errorResponseHandler: sharedReadError }
      );
    },
    /** Share a declared read. Owner only. */
    async approveSharedRead(
      documentId: string,
      name: string,
      request: ApproveSharedReadRequest
    ) {
      return await fetch<SharedReadResponse>(
        `${read(documentId, name)}/approve`,
        {
          method: 'POST',
          body: JSON.stringify(request),
          errorResponseHandler: sharedReadError,
        }
      );
    },
    /** Stop sharing a read. Owner only. */
    async revokeSharedRead(documentId: string, name: string) {
      return await fetch(`${read(documentId, name)}/revoke`, {
        method: 'POST',
      });
    },
    /** Re-run a kept-up-to-date read now. Owner only. */
    async refreshSharedRead(documentId: string, name: string) {
      return await fetch<SharedReadResponse>(
        `${read(documentId, name)}/refresh`,
        {
          method: 'POST',
          errorResponseHandler: sharedReadError,
        }
      );
    },
    /** The artifacts sharing reads of a database, for its share dialog. */
    async exposingDatabase(databaseId: string) {
      return await fetch<ExposingArtifactsResponse>(
        `/artifacts/databases/${encodeURIComponent(databaseId)}/exposing`
      );
    },
  };
}
