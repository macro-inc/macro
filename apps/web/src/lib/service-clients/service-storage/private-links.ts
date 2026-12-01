import { dssFetch } from './client';
import type { CreatePrivateLink } from './generated/schemas/createPrivateLink';
import type { CreatePrivateLinkEntityType } from './generated/schemas/createPrivateLinkEntityType';
import type { PrivateLinkCreated } from './generated/schemas/privateLinkCreated';
import type { ResolvedPrivateLink } from './generated/schemas/resolvedPrivateLink';

export type PrivateLinkEntityType = CreatePrivateLinkEntityType;

export type CreatePrivateLinkRequest = CreatePrivateLink;

export const privateLinksClient = {
  /** The same item and path always answer with the same token. */
  create: (request: CreatePrivateLinkRequest) =>
    dssFetch<PrivateLinkCreated>('/private-links', {
      method: 'POST',
      body: JSON.stringify(request),
    }),
  /**
   * Where a token leads, for a viewer with access through Macro's own
   * permissions. An unknown token and no access are the same `NOT_FOUND`.
   */
  resolve: (token: string) =>
    dssFetch<ResolvedPrivateLink>(
      `/private-links/${encodeURIComponent(token)}`
    ),
};
