import type { dssFetch } from './client';
import type { ArtifactReportDecision } from './generated/schemas/artifactReportDecision';
import type { ArtifactReportsResponse } from './generated/schemas/artifactReportsResponse';
import type { ArtifactResponse } from './generated/schemas/artifactResponse';
import type { ArtifactTeamSettings } from './generated/schemas/artifactTeamSettings';
import type { ArtifactVersionResponse } from './generated/schemas/artifactVersionResponse';
import type { ArtifactVersionsResponse } from './generated/schemas/artifactVersionsResponse';
import type { ArtifactViewResponse } from './generated/schemas/artifactViewResponse';
import type { ArtifactVisitorViewResponse } from './generated/schemas/artifactVisitorViewResponse';
import type { ReportArtifactRequest } from './generated/schemas/reportArtifactRequest';
import type { RestoreArtifactVersionRequest } from './generated/schemas/restoreArtifactVersionRequest';
import type { ReviewArtifactReportsRequest } from './generated/schemas/reviewArtifactReportsRequest';
import type { ViewArtifactRequest } from './generated/schemas/viewArtifactRequest';
import type { VisitorViewRequest } from './generated/schemas/visitorViewRequest';

/**
 * The `/artifacts` routes the web app uses: the artifact block, its public
 * page, and the team's public-link setting and report queue. The public view
 * and report routes take no credential; the fetch sends a session only when
 * there is one, so they answer a signed-out visitor too.
 */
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
  };
}
