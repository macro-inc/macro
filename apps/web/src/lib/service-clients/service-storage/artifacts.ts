import type { dssFetch } from './client';
import type { ArtifactConsentResponse } from './generated/schemas/artifactConsentResponse';
import type { ArtifactConsentStateResponse } from './generated/schemas/artifactConsentStateResponse';
import type { ArtifactCredentialResponse } from './generated/schemas/artifactCredentialResponse';
import type { ArtifactRailPinResponse } from './generated/schemas/artifactRailPinResponse';
import type { ArtifactRailPinsResponse } from './generated/schemas/artifactRailPinsResponse';
import type { ArtifactResponse } from './generated/schemas/artifactResponse';
import type { ArtifactVersionResponse } from './generated/schemas/artifactVersionResponse';
import type { ArtifactVersionsResponse } from './generated/schemas/artifactVersionsResponse';
import type { ArtifactViewResponse } from './generated/schemas/artifactViewResponse';
import type { RestoreArtifactVersionRequest } from './generated/schemas/restoreArtifactVersionRequest';
import type { ViewArtifactRequest } from './generated/schemas/viewArtifactRequest';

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
  };
}
