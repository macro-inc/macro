import type {
  AccountManagerGrant as AccountManagerGrantRecord,
  AccountManagerScope,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { MacroEntity } from '../entity';
import { User } from '../users/user';

/**
 * Every area of a person's account a grant can reach, in stored order:
 * `mail_read` (read, organize and draft mail; contacts), `mail_send` (send,
 * schedule and forward mail), `documents` (documents, projects, comments),
 * `tasks` (tasks and task templates), `channels` (channels, DMs, messages),
 * `calendar` (events) and `databases`. Anything else is refused to a manager.
 */
export const ACCOUNT_MANAGER_SCOPES = [
  'mail_read',
  'mail_send',
  'documents',
  'tasks',
  'channels',
  'calendar',
  'databases',
] as const satisfies readonly AccountManagerScope[];

/** A request for an agent account to manage a person's account, and what became of it. */
export class AccountManagerGrant extends MacroEntity<AccountManagerGrantRecord> {
  /** Construct a lazy grant handle. */
  static byId(client: MacroClient, id: string): AccountManagerGrant {
    return new AccountManagerGrant(client, id);
  }

  /** Seed from a fetched grant. */
  static from(
    client: MacroClient,
    record: AccountManagerGrantRecord,
  ): AccountManagerGrant {
    return new AccountManagerGrant(client, record.id, record);
  }

  protected async fetch(): Promise<AccountManagerGrantRecord> {
    return unwrap(
      await this.client.storage.getAccountManagerGrant({
        path: { id: this.id },
      }),
    );
  }

  /** Where the grant is: `pending`, `approved`, `active`, `declined`, `revoked`, or `expired`. */
  readonly status = this.field('status');

  /** The side that asked: `managed` or `manager`. */
  readonly requestedBy = this.field('requestedBy');

  /** When the request was made. */
  readonly createdAt = this.field('createdAt');

  /**
   * When the grant stops being usable: a pending request's or an unclaimed
   * approval's window, or active access's expiry (30 days from approval;
   * the managed person can renew it in Macro).
   */
  readonly expiresAt = this.field('expiresAt');

  /** When active access stops working if its token goes unused until then. */
  readonly idleExpiresAt = this.field('idleExpiresAt');

  /** When the request was approved. */
  readonly approvedAt = this.field('approvedAt');

  /** When the managed person last renewed the access. */
  readonly renewedAt = this.field('renewedAt');

  /** When the manager claimed the token. */
  readonly claimedAt = this.field('claimedAt');

  /** When the token was last used, to the minute. */
  readonly lastUsedAt = this.field('lastUsedAt');

  /**
   * What the grant reaches: the scopes asked for while it is pending, the
   * scopes approved from then on.
   */
  readonly scopes = this.field('scopes');

  /**
   * The account being managed.
   *
   * @readonly
   */
  async managed(): Promise<User> {
    return User.byId(this.client, (await this.detail.get()).managedUserId);
  }

  /**
   * The agent account doing the managing.
   *
   * @readonly
   */
  async manager(): Promise<User> {
    return User.byId(this.client, (await this.detail.get()).managerUserId);
  }

  /**
   * Approve a request you didn't make. Only the side that didn't ask can, and a person approves only signed in to the Macro app (an API key or token is refused with 403); an agent accepts with its own key.
   * The managed person may approve different `scopes` than were asked for
   * (any non-empty set); without them, the requested scopes are approved.
   * A manager approving a person's request can't change them.
   *
   * @destructive
   */
  async approve(
    options: { scopes?: readonly AccountManagerScope[] } = {},
  ): Promise<void> {
    await this.mutate((c) =>
      c.storage.respondToAccountManagerRequest({
        path: { id: this.id },
        body: {
          decision: 'approve',
          ...(options.scopes === undefined
            ? {}
            : { scopes: [...options.scopes] }),
        },
      }),
    );
  }

  /**
   * Decline a request you didn't make. Only the side that didn't ask can.
   *
   * @destructive
   */
  async decline(): Promise<void> {
    await this.mutate((c) =>
      c.storage.respondToAccountManagerRequest({
        path: { id: this.id },
        body: { decision: 'decline' },
      }),
    );
  }

  /**
   * Get the token for the managed account. Only the manager can, and only once:
   * save it now. Use it as the SDK's `token` to act as the managed account.
   *
   * @destructive
   */
  async claimToken(): Promise<string> {
    const claimed = await this.mutate((c) =>
      c.storage.claimAccountManagerToken({ path: { id: this.id } }),
    );
    return claimed.token;
  }

  /**
   * End the grant, stopping its token immediately. Either side can.
   *
   * @destructive
   * @idempotent
   */
  async revoke(): Promise<void> {
    await this.mutate((c) =>
      c.storage.revokeAccountManagerGrant({ path: { id: this.id } }),
    );
  }
}
