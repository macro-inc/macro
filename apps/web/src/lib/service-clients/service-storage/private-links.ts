import { dssFetch } from './client';

/**
 * Hand-written until the storage service's generated schemas include private
 * links (`bun run gen-api cloud-storage`); then these come from there.
 */
export type PrivateLinkEntityType =
  | 'document'
  | 'chat'
  | 'project'
  | 'channel'
  | 'agent_session'
  | 'initiative'
  | 'database'
  | 'call'
  | 'email_thread'
  | 'crm_pipeline';

export type CreatePrivateLinkRequest = {
  entityType: PrivateLinkEntityType;
  entityId: string;
  /** The in-app path relative to `/app`, e.g. `/md/<id>`. */
  path: string;
};

export type CreatePrivateLinkResponse = { token: string };

export type ResolvePrivateLinkResponse = { path: string };

export const privateLinksClient = {
  /** The same item and path always answer with the same token. */
  create: (request: CreatePrivateLinkRequest) =>
    dssFetch<CreatePrivateLinkResponse>('/private-links', {
      method: 'POST',
      body: JSON.stringify(request),
    }),
  /**
   * Where a token leads, for a viewer with access through Macro's own
   * permissions. An unknown token and no access are the same `NOT_FOUND`.
   */
  resolve: (token: string) =>
    dssFetch<ResolvePrivateLinkResponse>(
      `/private-links/${encodeURIComponent(token)}`
    ),
};
