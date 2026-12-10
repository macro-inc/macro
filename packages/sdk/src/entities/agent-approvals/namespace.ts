import type { AgentApprovalScreenshot } from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Channel } from '../channels/channel';
import type { User } from '../users/user';
import { type ApprovalDanger, ApprovalRequest } from './approval-request';

/** A screenshot of what the agent is about to do, stored as a file. */
export type ApprovalScreenshot = AgentApprovalScreenshot;

/**
 * An agent teammate's requests for people to approve dangerous actions. Only
 * the agent's own API key can use it.
 *
 * @mcp-exclude Approvals are asked and spent by the agent runtime's action gate, never by model-written code.
 */
export class AgentApprovalNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * Ask the people in a channel the agent is in to approve one dangerous
   * action. They answer on a card in the channel. An open request for the
   * same channel, danger and purpose is returned instead of a new one. Wait
   * for `agent_approvals.request.answered`, then `get()`; `use()` it right
   * before acting.
   *
   * @write
   */
  async request(opts: {
    channel: Channel;
    danger: ApprovalDanger;
    /** The question, shown quoted to people; 1 to 500 characters. */
    purpose: string;
    /** What the agent is about to do. */
    screenshot?: ApprovalScreenshot;
    /** People to ask, each in the channel; default the agent's responsible human. */
    addressedTo?: User[];
  }): Promise<ApprovalRequest> {
    const state = unwrap(
      await this.client.storage.agentApprovalsAgentRequest({
        body: {
          channelId: opts.channel.id,
          danger: opts.danger,
          purpose: opts.purpose,
          screenshot: opts.screenshot ?? null,
          addressedTo: opts.addressedTo?.map((user) => user.id) ?? [],
        },
      }),
    );
    return ApprovalRequest.fromState(this.client, state);
  }

  /** A handle to one of this agent's requests, by the id an event names. */
  byId(id: string): ApprovalRequest {
    return ApprovalRequest.byId(this.client, id);
  }
}
