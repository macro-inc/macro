import type { MacroClient } from '../../utils/client';
import { MacroApiError, unwrap } from '../../utils/unwrap';

/**
 * A 409 from cancelling a queued send: Macro is sending it now, so it can no
 * longer be cancelled and goes out. Nothing to retry.
 */
export class QueuedSendInProgressError extends MacroApiError {
  constructor(data: unknown) {
    super(409, data);
    this.name = 'QueuedSendInProgressError';
    this.message =
      'The queued send is being sent now and can no longer be cancelled; it goes out.';
  }
}

/**
 * A send or reply past the mailbox's send caps, accepted and queued: Macro
 * sends it once both caps fit, unless it is cancelled first.
 */
export class AgentMailQueued {
  private constructor(
    private readonly client: MacroClient,
    /** The queued send's id (`queued-…`) until it goes out. */
    readonly id: string,
  ) {}

  /** A handle to one of the mailbox's queued sends by id. */
  static byId(client: MacroClient, id: string): AgentMailQueued {
    return new AgentMailQueued(client, id);
  }

  /**
   * Cancel this queued send so it never goes out. Throws
   * `QueuedSendInProgressError` while Macro is sending it (it goes out), and
   * fails with not found once it is no longer queued (already sent or failed).
   *
   * @destructive
   */
  async cancel(): Promise<void> {
    const result = await this.client.email.cancelAgentMailboxQueuedSend({
      path: { queued_id: this.id },
    });
    if (result.response?.status === 409)
      throw new QueuedSendInProgressError(result.error);
    unwrap(result);
  }

  /** Identity only: a handle never serializes its client. */
  toJSON(): { id: string } {
    return { id: this.id };
  }
}
