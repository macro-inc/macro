import { v7 as uuidv7 } from 'uuid';
import type { PasswordAgentCreateSecret } from '../../../generated/storage/types.gen';
import { type IterationOptions, iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Team } from '../teams/team';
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
  wakeOf,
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
  forAgent(team: Team, attribution: AgentAttribution): AgentVault {
    return new AgentVault(this.client, team, attribution);
  }
}

/** A team's vault attributed to an agent process rather than a wake: it only fetches credentials. */
export type AgentRunVault = Pick<AgentVault, 'team' | 'fetchCredential'>;

/**
 * One team's vault for one agent wake. Every call recomputes the agent's
 * current access.
 *
 * @mcp-exclude Agent vault values must reach only the agent's secrets capability, never model context.
 */
export class AgentVault {
  constructor(
    private readonly client: MacroClient,
    /** The team that owns the vault. */
    readonly team: Team,
    private readonly attribution: AgentAttribution,
  ) {}

  /** Items the agent may use or request, newest first, metadata only; `maxItems` caps the total. */
  search(
    query?: string,
    opts?: IterationOptions,
  ): AsyncGenerator<PasswordItem> {
    return iterate('passwords.search', opts, {}, () =>
      paginate(async (cursor) => {
        const page = unwrap(
          await this.client.storage.passwordsAgentSearch({
            path: { team: this.team.id },
            headers: { 'X-Macro-Agent-Session-Id': wakeOf(this.attribution) },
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
   */
  async create(opts: {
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
  }): Promise<PasswordItem> {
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
   * One field of an item, for the agent runtime to send as a credential: only
   * the agent's own process may call it, and only in requests to the pinned
   * hosts. The value goes to an in-memory cache keyed by its `version`, never
   * to model context, a script, a log or disk.
   *
   * `use` pins an unpinned item on this first fetch; a pinned item refuses a
   * different `use` (`forbidden`), and an unpinned one without `use` answers
   * `credential_use_required`. Each fetch is audited and rate limited.
   */
  async fetchCredential(
    item: PasswordItem,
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
