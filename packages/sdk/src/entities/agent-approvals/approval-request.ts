import type {
  AgentApprovalDanger,
  AgentApprovalState,
  AgentApprovalStatus,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';

/** What makes an action an agent asks approval for dangerous. */
export type ApprovalDanger = AgentApprovalDanger;

/**
 * Where an approval request stands: `open` until an addressed person
 * answers, `approved` (the agent may act once, within the hour), `declined`,
 * or `expired` an hour after it was made.
 */
export type ApprovalStatus = AgentApprovalStatus;

/**
 * An agent's request, in a channel, for a person to approve one dangerous
 * action. Only the asking agent may read or use it.
 *
 * @mcp-exclude Approvals are asked and spent by the agent runtime's action gate, never by model-written code.
 */
export class ApprovalRequest {
  private constructor(
    private readonly client: MacroClient,
    /** The request's id. */
    readonly id: string,
    private state?: AgentApprovalState,
  ) {}

  /** A handle to a request from its state. */
  static fromState(
    client: MacroClient,
    state: AgentApprovalState,
  ): ApprovalRequest {
    return new ApprovalRequest(client, state.requestId, state);
  }

  /**
   * A handle to a request by id, as an `agent_approvals.request.*` event
   * names it, without state until `get` reads it.
   */
  static byId(client: MacroClient, id: string): ApprovalRequest {
    return new ApprovalRequest(client, id);
  }

  /** Status when this handle was read. */
  get status(): ApprovalStatus | undefined {
    return this.state?.status;
  }

  /** The danger it asks about, when known. */
  get danger(): ApprovalDanger | undefined {
    return this.state?.danger;
  }

  /** When an unanswered request lapses and an unused approval stops counting, when known. */
  get expiresAt(): string | undefined {
    return this.state?.expiresAt;
  }

  /** When a person answered, when known. */
  get answeredAt(): string | null | undefined {
    return this.state?.answeredAt;
  }

  /** When the agent spent the approval, when known. */
  get usedAt(): string | null | undefined {
    return this.state?.usedAt;
  }

  /** Read the request's current state. */
  async get(): Promise<ApprovalRequest> {
    this.state = unwrap(
      await this.client.storage.agentApprovalsAgentGet({
        path: { request: this.id },
      }),
    );
    return this;
  }

  /**
   * Spend the approval right before taking the action, naming its danger.
   * It succeeds once, while the request is approved and unexpired; any other
   * answer (`not_approved`, `expired`, `already_used`, `danger_mismatch`)
   * throws, and the agent must not act.
   */
  async use(danger: ApprovalDanger): Promise<ApprovalRequest> {
    this.state = unwrap(
      await this.client.storage.agentApprovalsAgentUse({
        path: { request: this.id },
        body: { danger },
      }),
    );
    return this;
  }
}
