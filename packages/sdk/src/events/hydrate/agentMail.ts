import { match } from 'ts-pattern';
import { AgentMailMessage } from '../../entities/agent-mailbox/message';
import type { MacroClient } from '../../utils/client';
import type { MacroEvent } from '../types';

export type AgentMailEvent = Extract<
  MacroEvent,
  { event_type: `mail.${string}` }
>;

/**
 * Attach the mailbox message to an agent mail event. The event carries ids
 * only; the message's content is untrusted mail, read through the handle.
 */
export function hydrateAgentMailEvent(
  client: MacroClient,
  event: AgentMailEvent,
) {
  return match(event)
    .with({ event_type: 'mail.received' }, ({ metadata }) => ({
      event_type: 'mail.received' as const,
      metadata,
      message: AgentMailMessage.byId(client, metadata.messageId),
      receivedAt: new Date(metadata.receivedAt),
      injectionRisk: metadata.injectionRisk,
      expectedFromDomain: metadata.expectedFromDomain ?? undefined,
      traceparent: metadata.traceparent ?? undefined,
    }))
    .exhaustive((unknown) => {
      console.warn('macro sdk: unknown agent mail event', unknown);
      return undefined;
    });
}
