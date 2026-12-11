import type {
  PasswordAgentCredentialRequestState,
  PasswordCredentialNeed,
  PasswordCredentialRequestStatus,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Team } from '../teams/team';
import { type AgentWake, PasswordItem } from './item';

/** What kind of credential an agent asks people for. */
export type CredentialNeed = PasswordCredentialNeed;

/**
 * Where a credential request stands: `open` until a person answers,
 * `answered` (usable now), `pending_review` (its reviewers must still
 * approve), `declined`, or `expired` 24 hours after it was made.
 */
export type CredentialRequestStatus = PasswordCredentialRequestStatus;

/**
 * An agent's request, in a channel, for a credential. People answer it with a
 * vault item; the value never passes through the request, the channel or the
 * event. Once answered, use the item through the vault.
 *
 * @mcp-exclude Agent vault values must reach only the agent's secrets capability, never model context.
 */
export class CredentialRequest {
  private constructor(
    private readonly client: MacroClient,
    /** The team whose vault answers the request. */
    readonly team: Team,
    private readonly attribution: AgentWake,
    /** The request's id. */
    readonly id: string,
    private state?: PasswordAgentCredentialRequestState,
  ) {}

  /** A handle to a request from its state. */
  static fromState(
    client: MacroClient,
    team: Team,
    attribution: AgentWake,
    state: PasswordAgentCredentialRequestState,
  ): CredentialRequest {
    return new CredentialRequest(
      client,
      team,
      attribution,
      state.requestId,
      state,
    );
  }

  /**
   * A handle to a request by id, as a `passwords.credential_request.*`
   * event names it, without state until `refresh` reads it.
   */
  static byId(
    client: MacroClient,
    team: Team,
    attribution: AgentWake,
    id: string,
  ): CredentialRequest {
    return new CredentialRequest(client, team, attribution, id);
  }

  /** Status when this handle was read. */
  get status(): CredentialRequestStatus | undefined {
    return this.state?.status;
  }

  /** When an unanswered request lapses, when known. */
  get expiresAt(): string | undefined {
    return this.state?.expiresAt;
  }

  /**
   * The item a person answered with, while it exists. Check its access before
   * use: an item awaiting review is not usable yet.
   */
  get item(): PasswordItem | undefined {
    const item = this.state?.item;
    return item
      ? PasswordItem.byId(this.client, this.team, this.attribution, item.itemId)
      : undefined;
  }

  /**
   * Read the request's current state; only the asking agent may.
   *
   * @experimental enable-passwords-v1
   * @experimental enable-agent-teammates
   * @readonly
   */
  async refresh(): Promise<CredentialRequest> {
    this.state = unwrap(
      await this.client.storage.passwordsAgentCredentialRequest({
        path: { team: this.team.id, request: this.id },
        headers: { 'X-Macro-Agent-Session-Id': this.attribution.wake },
      }),
    );
    return this;
  }
}
