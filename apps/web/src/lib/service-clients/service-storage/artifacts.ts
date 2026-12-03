import { type ResultError, ThrownResultError } from '@core/util/result';
import { type BaseFetchErrorCode, statusError } from '@core/util/safeFetch';
import type { dssFetch } from './client';
import { errorBody } from './databases';
import type { ApproveRefreshRequest } from './generated/schemas/approveRefreshRequest';
import type { ApproveSharedReadRequest } from './generated/schemas/approveSharedReadRequest';
import type { ArtifactConsentResponse } from './generated/schemas/artifactConsentResponse';
import type { ArtifactConsentStateResponse } from './generated/schemas/artifactConsentStateResponse';
import type { ArtifactCredentialResponse } from './generated/schemas/artifactCredentialResponse';
import type { ArtifactGalleryEntryResponse } from './generated/schemas/artifactGalleryEntryResponse';
import type { ArtifactGalleryListing } from './generated/schemas/artifactGalleryListing';
import type { ArtifactGalleryResponse } from './generated/schemas/artifactGalleryResponse';
import type { ArtifactHomeWidgetOrderRequest } from './generated/schemas/artifactHomeWidgetOrderRequest';
import type { ArtifactHomeWidgetResponse } from './generated/schemas/artifactHomeWidgetResponse';
import type { ArtifactHomeWidgetSettings } from './generated/schemas/artifactHomeWidgetSettings';
import type { ArtifactHomeWidgetsResponse } from './generated/schemas/artifactHomeWidgetsResponse';
import type { ArtifactRailPinResponse } from './generated/schemas/artifactRailPinResponse';
import type { ArtifactRailPinsResponse } from './generated/schemas/artifactRailPinsResponse';
import type { ArtifactReportDecision } from './generated/schemas/artifactReportDecision';
import type { ArtifactReportsResponse } from './generated/schemas/artifactReportsResponse';
import type { ArtifactResponse } from './generated/schemas/artifactResponse';
import type { ArtifactTeamSettings } from './generated/schemas/artifactTeamSettings';
import type { ArtifactVersionResponse } from './generated/schemas/artifactVersionResponse';
import type { ArtifactVersionsResponse } from './generated/schemas/artifactVersionsResponse';
import type { ArtifactViewResponse } from './generated/schemas/artifactViewResponse';
import type { ArtifactVisitorViewResponse } from './generated/schemas/artifactVisitorViewResponse';
import type { ExposingArtifactsResponse } from './generated/schemas/exposingArtifactsResponse';
import type { RefreshesResponse } from './generated/schemas/refreshesResponse';
import type { RefreshPreviewResponse } from './generated/schemas/refreshPreviewResponse';
import type { RefreshResponse } from './generated/schemas/refreshResponse';
import type { RemixArtifactRequest } from './generated/schemas/remixArtifactRequest';
import type { ReportArtifactRequest } from './generated/schemas/reportArtifactRequest';
import type { RestoreArtifactVersionRequest } from './generated/schemas/restoreArtifactVersionRequest';
import type { ReviewArtifactReportsRequest } from './generated/schemas/reviewArtifactReportsRequest';
import type { SharedReadPreviewResponse } from './generated/schemas/sharedReadPreviewResponse';
import type { SharedReadResponse } from './generated/schemas/sharedReadResponse';
import type { SharedReadsResponse } from './generated/schemas/sharedReadsResponse';
import type { ViewArtifactRequest } from './generated/schemas/viewArtifactRequest';
import type { VisitorViewRequest } from './generated/schemas/visitorViewRequest';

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

/** An artifact on the person's Home, with what it shows. */
export type ArtifactHomeWidget = ArtifactHomeWidgetResponse;

/** What a Home widget shows: its scene, props and last measured height. */
export type { ArtifactHomeWidgetSettings };

/** One artifact in the team gallery. */
export type ArtifactGalleryEntry = ArtifactGalleryEntryResponse;

/**
 * The `/artifacts` routes the web app uses: the artifact block, its runtime,
 * its public page, and the team's public-link setting and report queue. The
 * public view and report routes take no credential; the fetch sends a
 * session only when there is one, so they answer a signed-out visitor too.
 */
/** A refusal of a person's own view: only the artifact's link lets them in. */
export type LinkOnlyError = ResultError<BaseFetchErrorCode> & {
  linkOnly: true;
};

/** Words a refusal by status, marking the `link_only` one. */
async function viewErrorHandler(
  response: Response
): Promise<ResultError<BaseFetchErrorCode>> {
  const body = (await response.json().catch(() => null)) as {
    code?: string;
  } | null;
  const error = statusError(response.status);
  if (body?.code !== 'link_only') return error;
  const linkOnly: LinkOnlyError = { ...error, linkOnly: true };
  return linkOnly;
}

/**
 * Whether `error` is the service refusing a person their own view because
 * only the artifact's link lets them in, so they get the visitor's view.
 */
export function isLinkOnly(error: unknown): boolean {
  return (
    error instanceof ThrownResultError &&
    error.errors.some(
      (entry) =>
        'linkOnly' in entry && (entry as Partial<LinkOnlyError>).linkOnly
    )
  );
}

export function createArtifactsClient(fetch: typeof dssFetch) {
  const base = (documentId: string) =>
    `/artifacts/${encodeURIComponent(documentId)}`;
  const read = (documentId: string, name: string) =>
    `${base(documentId)}/shared/${encodeURIComponent(name)}`;
  const refresh = (documentId: string, name: string) =>
    `${base(documentId)}/refresh/${encodeURIComponent(name)}`;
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
        errorResponseHandler: viewErrorHandler,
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
    /** The artifacts on the person's Home that they can still open, in order. */
    async homeWidgets() {
      return await fetch<ArtifactHomeWidgetsResponse>(
        '/artifacts/home-widgets'
      );
    },
    /** Add an artifact last on the person's Home; 409 when Home is full. */
    async addHomeWidget(
      documentId: string,
      settings: ArtifactHomeWidgetSettings
    ) {
      return await fetch(`${base(documentId)}/home-widget`, {
        method: 'PUT',
        body: JSON.stringify(settings),
      });
    },
    /** Replace a widget's settings; 404 when it is not on the person's Home. */
    async updateHomeWidget(
      documentId: string,
      settings: ArtifactHomeWidgetSettings
    ) {
      return await fetch(`${base(documentId)}/home-widget`, {
        method: 'PATCH',
        body: JSON.stringify(settings),
      });
    },
    /** Remove an artifact from the person's Home. */
    async removeHomeWidget(documentId: string) {
      return await fetch(`${base(documentId)}/home-widget`, {
        method: 'DELETE',
      });
    },
    /** Put the person's Home widgets in this order. */
    async reorderHomeWidgets(documentIds: string[]) {
      const request: ArtifactHomeWidgetOrderRequest = { documentIds };
      return await fetch('/artifacts/home-widgets/order', {
        method: 'PUT',
        body: JSON.stringify(request),
      });
    },
    /** Remix the artifact into a new one the caller owns. */
    async remix(documentId: string, request: RemixArtifactRequest) {
      return await fetch<ArtifactResponse>(`${base(documentId)}/remix`, {
        method: 'POST',
        body: JSON.stringify(request),
      });
    },
    /** The caller's team's gallery: listed artifacts they can open. */
    async gallery() {
      return await fetch<ArtifactGalleryResponse>('/artifacts/gallery');
    },
    /** Whether the artifact is listed in its team's gallery; its owner only. */
    async galleryListing(documentId: string) {
      return await fetch<ArtifactGalleryListing>(`${base(documentId)}/gallery`);
    },
    /** List or unlist the artifact in its team's gallery; its owner only. */
    async setGalleryListing(documentId: string, listed: boolean) {
      const request: ArtifactGalleryListing = { listed };
      return await fetch<ArtifactGalleryListing>(
        `${base(documentId)}/gallery`,
        {
          method: 'PUT',
          body: JSON.stringify(request),
        }
      );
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
    /**
     * The public page: the current version, with a token that names nobody.
     * Not found when the link isn't public or the page doesn't serve.
     */
    async publicView(documentId: string, request: VisitorViewRequest) {
      return await fetch<ArtifactVisitorViewResponse>(
        `${base(documentId)}/public`,
        { method: 'POST', body: JSON.stringify(request) }
      );
    },
    /** The owner's View as visitor: the public page, link on or not. */
    async visitorPreview(documentId: string, request: VisitorViewRequest) {
      return await fetch<ArtifactVisitorViewResponse>(
        `${base(documentId)}/visitor-preview`,
        { method: 'POST', body: JSON.stringify(request) }
      );
    },
    /** Report a public page to its owner's team admins. */
    async report(documentId: string, request: ReportArtifactRequest) {
      return await fetch(`${base(documentId)}/reports`, {
        method: 'POST',
        body: JSON.stringify(request),
      });
    },
    /** Whether the caller's team allows public artifact links. */
    async teamSettings() {
      return await fetch<ArtifactTeamSettings>('/artifacts/team-settings');
    },
    /** Change the team's artifact settings; team admins and owners only. */
    async updateTeamSettings(settings: ArtifactTeamSettings) {
      return await fetch<ArtifactTeamSettings>('/artifacts/team-settings', {
        method: 'PUT',
        body: JSON.stringify(settings),
      });
    },
    /** Open reports of public pages the team's members own; team admins only. */
    async reports() {
      return await fetch<ArtifactReportsResponse>('/artifacts/reports');
    },
    /** Take a reported page down (its link turns off) or keep it; either closes its reports. */
    async reviewReports(documentId: string, decision: ArtifactReportDecision) {
      const request: ReviewArtifactReportsRequest = { decision };
      return await fetch(
        `/artifacts/reports/${encodeURIComponent(documentId)}/review`,
        { method: 'POST', body: JSON.stringify(request) }
      );
    },
    /**
     * The stored picture of the artifact's page for its card on the
     * Artifacts page: WebP bytes. `NOT_FOUND` until one is rendered, and
     * `FORBIDDEN` for a person who may not see it, including one whom only
     * the artifact's public link lets in.
     */
    async preview(documentId: string) {
      return await fetch<Uint8Array<ArrayBuffer>>(
        `${base(documentId)}/preview`
      );
    },
    /** Every read the artifact declares or shares, for its side panel. */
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
    /** Every routine the artifact's pages may run, for its side panel. */
    async refreshes(documentId: string) {
      return await fetch<RefreshesResponse>(`${base(documentId)}/refresh`);
    },
    /** What approving a refresh would let pages run. Owner only. */
    async previewRefresh(documentId: string, name: string) {
      return await fetch<RefreshPreviewResponse>(
        `${refresh(documentId, name)}/preview`
      );
    },
    /** Let pages run a declared refresh's routine. Owner only. */
    async approveRefresh(
      documentId: string,
      name: string,
      request: ApproveRefreshRequest
    ) {
      return await fetch<RefreshResponse>(
        `${refresh(documentId, name)}/approve`,
        { method: 'POST', body: JSON.stringify(request) }
      );
    },
    /** Stop letting pages run a refresh's routine. Owner only. */
    async revokeRefresh(documentId: string, name: string) {
      return await fetch(`${refresh(documentId, name)}/revoke`, {
        method: 'POST',
      });
    },
    /** The artifacts sharing reads of a database, for its share dialog. */
    async exposingDatabase(databaseId: string) {
      return await fetch<ExposingArtifactsResponse>(
        `/artifacts/databases/${encodeURIComponent(databaseId)}/exposing`
      );
    },
  };
}
