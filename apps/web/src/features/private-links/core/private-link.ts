import type {
  CreatePrivateLinkRequest,
  PrivateLinkEntityType,
} from '@service-storage/private-links';
import { match } from 'ts-pattern';

/** What a private link is made for: the item, and where in the app it opens. */
export type PrivateLinkTarget = CreatePrivateLinkRequest;

/** A private link's token: 22 letters and digits. */
const TOKEN = /^[A-Za-z0-9]{22}$/;

export function isPrivateLinkToken(token: string): boolean {
  return TOKEN.test(token);
}

/** The private link a token makes, on the web app's origin. */
export function privateLinkUrl(origin: string, token: string): string {
  return `${origin}/app/l/${token}`;
}

/**
 * The private-link entity for an item type, as the share menu, entity rows and
 * message actions name it. Types a private link can't be made for (forms,
 * external chats, runtimes, people, calendar events) have none.
 */
export function privateLinkEntityType(
  itemType: string
): PrivateLinkEntityType | undefined {
  return (
    match(itemType)
      .with(
        'document',
        'chat',
        'project',
        'channel',
        'agent_session',
        'initiative',
        'database',
        'call',
        'email_thread',
        'crm_pipeline',
        (type) => type
      )
      .with('email', 'thread', () => 'email_thread' as const)
      // A message links into its channel.
      .with('channel_message', 'channel_thread', () => 'channel' as const)
      .otherwise(() => undefined)
  );
}

/** Query keys a copied link may carry that say nothing about where it opens. */
const NOT_LOCATION_PARAMS = ['referral_code'];

/**
 * The in-app path of an ordinary app link, relative to `/app`, with its
 * query: `https://macro.com/app/md/1?x=2` is `/md/1?x=2`.
 */
export function privateLinkPath(appUrl: string): string | undefined {
  let url: URL;
  try {
    url = new URL(appUrl);
  } catch {
    return undefined;
  }
  if (!url.pathname.startsWith('/app/')) return undefined;

  for (const key of NOT_LOCATION_PARAMS) url.searchParams.delete(key);
  return `${url.pathname.slice('/app'.length)}${url.search}`;
}

/**
 * The private link for an item, from its type, id and the ordinary link the
 * app copies for it. Undefined when a private link can't be made for it.
 */
export function privateLinkTarget(
  itemType: string,
  entityId: string,
  appUrl: string
): PrivateLinkTarget | undefined {
  const entityType = privateLinkEntityType(itemType);
  const path = privateLinkPath(appUrl);
  if (!entityType || !path || !entityId) return undefined;

  return { entityType, entityId, path };
}
