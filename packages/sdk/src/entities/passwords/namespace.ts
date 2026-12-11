import { v7 as uuidv7 } from 'uuid';
import type { PasswordAgentCreateSecret } from '../../../generated/storage/types.gen';
import { type IterationOptions, iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Channel } from '../channels/channel';
import type { Team } from '../teams/team';
import type { User } from '../users/user';
import { type CredentialNeed, CredentialRequest } from './credential-request';
import {
  type AgentAttribution,
  type AgentRun,
  type AgentWake,
  type CredentialUse,
  credentialHeaders,
  type FetchedCredential,
  PasswordItem,
  type SecretSelector,
  vaultHeaders,
} from './item';

/**
 * Team vault access for the authenticated agent. Only the agent's own API key
 * can use it; human vault routes are not part of the SDK.
 *
 * @mcp-exclude Agent vault values must reach only the agent's secrets capability, never model context.
 */
export class PasswordNamespace {
  constructor(private readonly client: MacroClient) {}

  /** The team's vault as this agent sees it during one wake. */
  forAgent(team: Team, attribution: AgentWake): AgentVault;
  /**
   * The team's vault for the agent's own process between wakes (a listener),
   * attributed to the run id it minted at start: credential fetches only.
   */
  forAgent(team: Team, attribution: AgentRun): AgentRunVault;
  forAgent<Attribution extends AgentAttribution>(
    team: Team,
    attribution: Attribution,
  ): AgentVault<Attribution> {
    return new AgentVault(this.client, team, attribution);
  }
}

/** A team's vault attributed to an agent process rather than a wake: it only fetches credentials. */
export type AgentRunVault = AgentVault<AgentRun>;

/**
 * One team's vault for one agent wake. Every call recomputes the agent's
 * current access.
 *
 * @mcp-exclude Agent vault values must reach only the agent's secrets capability, never model context.
 */
export class AgentVault<Attribution extends AgentAttribution = AgentWake> {
  constructor(
    private readonly client: MacroClient,
    /** The team that owns the vault. */
    readonly team: Team,
    private readonly attribution: Attribution,
  ) {}

  /**
   * Items the agent may use or request, newest first, metadata only; `maxItems` caps the total.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  search(
    this: AgentVault<AgentWake>,
    query?: string,
    opts?: IterationOptions,
  ): AsyncGenerator<PasswordItem> {
    return iterate('passwords.search', opts, {}, () =>
      paginate(async (cursor) => {
        const page = unwrap(
          await this.client.storage.passwordsAgentSearch({
            path: { team: this.team.id },
            headers: { 'X-Macro-Agent-Session-Id': this.attribution.wake },
            query: { q: query ?? null, cursor: cursor ?? null },
          }),
        );
        return {
          items: page.items.map((hit) =>
            PasswordItem.fromHit(this.client, this.team, this.attribution, hit),
          ),
          nextCursor: page.nextCursor,
        };
      }),
    );
  }

  /**
   * Create a login or API item owned by the team and usable by this agent at
   * once. A retry with the same `operationId` returns the same item.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @write
   */
  async create(
    this: AgentVault<AgentWake>,
    opts: {
      name: string;
      url?: string;
      secret: PasswordAgentCreateSecret;
      /**
       * Pins where and how the item may be used as a credential, so the
       * agent's runtime can use it at once. Agents can't change a pin later.
       */
      use?: CredentialUse;
      /** UUIDv7 stable across retries; generated when omitted. */
      operationId?: string;
    },
  ): Promise<PasswordItem> {
    const result = unwrap(
      await this.client.storage.passwordsAgentCreate({
        path: { team: this.team.id },
        headers: vaultHeaders(this.attribution),
        body: {
          operationId: opts.operationId ?? uuidv7(),
          name: opts.name,
          url: opts.url ?? null,
          secret: opts.secret,
          use: opts.use ?? null,
        },
      }),
    );
    return PasswordItem.fromHit(
      this.client,
      this.team,
      this.attribution,
      result.item,
    );
  }

  /**
   * Ask the people in a channel the agent is in for a credential, when the
   * vault has none it may use. People answer on a card with a vault item; the
   * value never passes through the channel. An open request for the same
   * channel, need and host is returned instead of a new one. Wait for
   * `passwords.credential_request.answered`, then `refresh()`.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @write
   */
  async requestCredential(
    this: AgentVault<AgentWake>,
    opts: {
      channel: Channel;
      need: CredentialNeed;
      /** The site the credential is for, when known. */
      host?: string;
      /** Why, shown quoted to people; 1 to 500 characters. */
      purpose: string;
      /** People to ask, each in the channel (default the agent's responsible human); the announcement mentions them, and any participant who may manage an item can answer. */
      addressedTo?: User[];
    },
  ): Promise<CredentialRequest> {
    const state = unwrap(
      await this.client.storage.passwordsAgentRequestCredential({
        path: { team: this.team.id },
        headers: vaultHeaders(this.attribution),
        body: {
          channelId: opts.channel.id,
          need: opts.need,
          host: opts.host ?? null,
          purpose: opts.purpose,
          addressedTo: opts.addressedTo?.map((user) => user.id) ?? null,
        },
      }),
    );
    return CredentialRequest.fromState(
      this.client,
      this.team,
      this.attribution,
      state,
    );
  }

  /**
   * One field of an item, for the agent runtime to send as a credential: only
   * the agent's own process may call it, and only in requests to the pinned
   * hosts. The value goes to an in-memory cache keyed by its `version`, never
   * to model context, a script, a log or disk.
   *
   * `use` pins an unpinned item on this first fetch; a pinned item refuses a
   * different `use` (`forbidden`), and an unpinned one without `use` answers
   * `credential_use_required`. Each fetch is audited and rate limited.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  async fetchCredential(
    item: PasswordItem<AgentAttribution>,
    field: SecretSelector,
    use?: CredentialUse,
  ): Promise<FetchedCredential> {
    return unwrap(
      await this.client.storage.passwordsAgentFetchCredential({
        path: { team: this.team.id, item: item.id },
        headers: credentialHeaders(this.attribution),
        body: { field, use: use ?? null },
      }),
    );
  }
}
