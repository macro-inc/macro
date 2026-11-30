import type { dssFetch } from './client';
import type { ArtifactResponse } from './generated/schemas/artifactResponse';
import type { ArtifactVersionResponse } from './generated/schemas/artifactVersionResponse';
import type { ArtifactVersionsResponse } from './generated/schemas/artifactVersionsResponse';
import type { ArtifactViewResponse } from './generated/schemas/artifactViewResponse';
import type { RestoreArtifactVersionRequest } from './generated/schemas/restoreArtifactVersionRequest';
import type { ViewArtifactRequest } from './generated/schemas/viewArtifactRequest';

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
