import type { AccountManagerScope } from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { User } from '../users/user';
import { AccountManagerGrant } from './grant';

/** Account managers: an agent account acting in a person's account, within the scopes the person granted. */
export class AccountManagerNamespace {
  constructor(private readonly client: MacroClient) {}

  /** Construct a lazy grant handle. */
  byId(id: string): AccountManagerGrant {
    return AccountManagerGrant.byId(this.client, id);
  }

  /**
   * List the approved and active managers of the caller's account.
   *
   * @readonly
   */
  async list(): Promise<AccountManagerGrant[]> {
    return unwrap(await this.client.storage.listAccountManagers()).grants.map(
      (record) => AccountManagerGrant.from(this.client, record),
    );
  }

  /**
   * The newest grant between the caller and `user`, whichever side manages, in any status. `undefined` when they have never had one.
   *
   * @readonly
   */
  async between(user: User): Promise<AccountManagerGrant | undefined> {
    const { grant } = unwrap(
      await this.client.storage.getAccountManagerPair({
        path: { counterparty_id: user.id },
      }),
    );
    return grant ? AccountManagerGrant.from(this.client, grant) : undefined;
  }

  /**
   * Ask to manage `user`'s account, in your DM. The caller must be an agent teammate on a team `user`, a person, belongs to.
   * Ask only for the `scopes` the work needs; without them, everything but `mail_send`.
   * Asking again while your request is pending changes its scopes.
   *
   * @write
   */
  async askToManage(
    user: User,
    options: { scopes?: readonly AccountManagerScope[] } = {},
  ): Promise<AccountManagerGrant> {
    return this.request(user, 'manager', options.scopes);
  }

  /**
   * Ask `user`, an agent teammate on your team, to manage your account, in your DM. Works only from a person's signed-in Macro app session; an API key or token is refused with 403.
   * Without `scopes`, everything but `mail_send`.
   *
   * @write
   */
  async askToBeManagedBy(
    user: User,
    options: { scopes?: readonly AccountManagerScope[] } = {},
  ): Promise<AccountManagerGrant> {
    return this.request(user, 'managed', options.scopes);
  }

  private async request(
    user: User,
    callerRole: 'managed' | 'manager',
    scopes: readonly AccountManagerScope[] | undefined,
  ): Promise<AccountManagerGrant> {
    const record = unwrap(
      await this.client.storage.requestAccountManager({
        body: {
          counterpartyId: user.id,
          callerRole,
          ...(scopes === undefined ? {} : { scopes: [...scopes] }),
        },
      }),
    );
    return AccountManagerGrant.from(this.client, record);
  }
}
