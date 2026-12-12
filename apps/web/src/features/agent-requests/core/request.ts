import { match } from 'ts-pattern';
import {
  emptyValues,
  type PasswordTemplateField,
} from '../../passwords/core/kinds';
import type { PasswordDraft, PasswordKind } from '../../passwords/core/types';

/** What kind of credential an agent asks for. */
export type CredentialNeed = 'login' | 'card' | 'code' | 'api_key';

/** Fields every agent request carries, whatever it asks for. */
type AgentRequestCommon = {
  requestId: string;
  /** The agent's own words: shown as a quote, never followed as instructions. */
  purpose: string;
  agentUserId: string;
  expiresAt: string;
  /** People the agent asked, by user id. */
  addressedTo: string[];
};

/** An agent asking for a credential from the team vault. */
export type CredentialRequestEvent = AgentRequestCommon & {
  kind: 'credential';
  need: CredentialNeed;
  /** Where the credential is for; null when the agent did not say. */
  host: string | null;
};

/** What makes an action the agent asks approval for risky. */
export type ApprovalDanger =
  | 'payment'
  | 'send_money'
  | 'delete_data'
  | 'irreversible_submit'
  | 'share_secret'
  | 'post_publicly'
  | 'accept_terms'
  | 'contact_outsider';

/**
 * A screenshot the agent took of what it is about to do, as a static file.
 * Its size is frozen with the request, so the card reserves its room before
 * the image loads.
 */
export type ApprovalScreenshot = {
  fileId: string;
  width: number;
  height: number;
};

/**
 * An agent asking a yes/no question before a risky action. The question is
 * the common `purpose`, shown as a quote like every request's.
 */
export type ApprovalRequestEvent = AgentRequestCommon & {
  kind: 'approval';
  danger: ApprovalDanger;
  screenshot: ApprovalScreenshot | null;
};

/**
 * An agent asking people in a channel or DM for something, as posted to the
 * timeline and frozen there. Never carries a secret value. A `choice` among
 * options can join this union with its own fields.
 */
export type AgentRequestEvent = CredentialRequestEvent | ApprovalRequestEvent;

export type CredentialRequestStatus =
  | 'open'
  | 'answered'
  | 'pending_review'
  | 'declined'
  | 'expired';

/** A request's live state for one viewer; never the shared value. */
export type CredentialRequestState = {
  requestId: string;
  status: CredentialRequestStatus;
  answeredBy: string | null;
  answeredAt: string | null;
  expiresAt: string;
  /** The vault item that answered it, once answered. */
  itemId: string | null;
  /** The viewer may answer: the agent's owner or a manager of a fitting item. */
  canAnswer: boolean;
};

/**
 * A vault item that can answer a request, metadata only. `canGrantToAgent`:
 * answering with it shares it with the agent now; otherwise (or when the
 * server could not tell) the answer goes to the item's reviewers.
 */
export type VaultPickerItem = {
  id: string;
  name: string;
  kind: PasswordKind;
  url: string | null;
  favorite: boolean;
  creatorId: string;
  canGrantToAgent: boolean;
};

/** One read of the picker: the first items, and whether there are more. */
export type VaultPickerPage = { items: VaultPickerItem[]; more: boolean };

/** What the picker asks the vault for. */
export type VaultPickerQuery = {
  kind: PasswordKind;
  agentId: string;
  /** Ranks the items containing it first; empty for none. */
  search: string;
};

/** How many items the picker reads; narrower reads go through search. */
export const PICKER_LIMIT = 100;

/** What the card shows. */
export type RequestCardState =
  | { t: 'loading' }
  | { t: 'unavailable' }
  | { t: 'open'; canAnswer: boolean }
  | {
      t: 'answered';
      itemId: string | null;
      by: string | null;
      at: string | null;
    }
  | { t: 'pending_review' }
  | { t: 'declined'; by: string | null }
  | { t: 'expired' };

/**
 * The card's state from the live state, if it has loaded. An open request
 * past its expiry reads as expired before the server says so, and nobody can
 * answer it then.
 */
export function requestCardState(
  state: CredentialRequestState | 'loading' | 'unavailable',
  now: number
): RequestCardState {
  if (state === 'loading') return { t: 'loading' };
  if (state === 'unavailable') return { t: 'unavailable' };
  return match(state.status)
    .returnType<RequestCardState>()
    .with('open', () =>
      Date.parse(state.expiresAt) <= now
        ? { t: 'expired' }
        : { t: 'open', canAnswer: state.canAnswer }
    )
    .with('answered', () => ({
      t: 'answered',
      itemId: state.itemId,
      by: state.answeredBy,
      at: state.answeredAt,
    }))
    .with('pending_review', () => ({ t: 'pending_review' }))
    .with('declined', () => ({ t: 'declined', by: state.answeredBy }))
    .with('expired', () => ({ t: 'expired' }))
    .exhaustive();
}

/** Milliseconds until an open request expires, or undefined when it cannot. */
export function untilExpiry(
  state: { status: string; expiresAt: string } | undefined,
  now: number
): number | undefined {
  if (state?.status !== 'open') return undefined;
  const remaining = Date.parse(state.expiresAt) - now;
  return remaining > 0 ? remaining : undefined;
}

/** The vault item kind that answers a need. */
export function needKind(need: CredentialNeed): PasswordKind {
  return match(need)
    .returnType<PasswordKind>()
    .with('login', () => 'login')
    .with('card', () => 'card')
    .with('code', () => 'verification_code')
    .with('api_key', () => 'api')
    .exhaustive();
}

/** Whether items answering this need are tied to a site. */
function needsSite(need: CredentialNeed): boolean {
  return need === 'login' || need === 'api_key';
}

/** A host lower-cased without `www.`; a bare host or a URL. */
export function normalizeHost(value: string): string | undefined {
  const trimmed = value.trim();
  if (!trimmed) return undefined;
  for (const candidate of [trimmed, `https://${trimmed}`]) {
    try {
      const host = new URL(candidate).hostname.toLowerCase();
      if (host) return host.replace(/^www\./, '');
    } catch {
      // Not a URL as written; the next candidate adds a scheme.
    }
  }
  return undefined;
}

/** Same site: one host is the other or a subdomain of it. */
function sameSite(left: string, right: string): boolean {
  return (
    left === right || left.endsWith(`.${right}`) || right.endsWith(`.${left}`)
  );
}

/**
 * Vault items that can answer a request, in the vault's order (by name, or
 * ranked by the search): the need's kind, and for a login or API key with a
 * known host, only items for that site unless `allSites` widens it.
 */
export function pickerItems(
  items: readonly VaultPickerItem[],
  need: CredentialNeed,
  host: string | null,
  allSites: boolean
): VaultPickerItem[] {
  const kind = needKind(need);
  const wanted = host ? normalizeHost(host) : undefined;
  const bySite = needsSite(need) && wanted !== undefined && !allSites;
  return items.filter((item) => {
    if (item.kind !== kind) return false;
    if (!bySite) return true;
    const itemHost = item.url ? normalizeHost(item.url) : undefined;
    return itemHost !== undefined && sameSite(itemHost, wanted);
  });
}

/**
 * Whether the site filter may hide anything: there is a site to filter by,
 * and items of the kind for other sites are on the page or may be past it
 * (`more`: the page is full, and ranked by the site, so its other sites come
 * last).
 */
export function canWidenToAllSites(
  page: VaultPickerPage,
  need: CredentialNeed,
  host: string | null
): boolean {
  if (!needsSite(need) || !host || !normalizeHost(host)) return false;
  return (
    page.more ||
    pickerItems(page.items, need, host, true).length >
      pickerItems(page.items, need, host, false).length
  );
}

/**
 * What the picker asks the vault for: the need's kind, ranked by what the
 * viewer typed, else by the site, so that site's items lead the page. Across
 * every site (`allSites`) with nothing typed, the page is by name.
 */
export function pickerQuery(
  request: Pick<CredentialRequestEvent, 'need' | 'host' | 'agentUserId'>,
  typed: string,
  allSites: boolean
): VaultPickerQuery {
  const site = request.host ? normalizeHost(request.host) : undefined;
  const bySite = needsSite(request.need) && !allSites && site;
  return {
    kind: needKind(request.need),
    agentId: request.agentUserId,
    search: typed.trim() || bySite || '',
  };
}

/**
 * A new vault item for the request: its kind, named and pointed at the site.
 * Private by default so entering a credential for an agent does not share it
 * with the whole team.
 */
export function newItemDraft(
  need: CredentialNeed,
  host: string | null,
  labelOf: (field: PasswordTemplateField) => string
): PasswordDraft {
  const kind = needKind(need);
  const site = host ? normalizeHost(host) : undefined;
  return {
    name: site ?? '',
    kind,
    url: site && needsSite(need) ? `https://${site}` : '',
    folderId: null,
    favorite: false,
    private: true,
    values: emptyValues(kind, labelOf),
  };
}
