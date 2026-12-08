import type { CodeMode } from './code.ts';

/** What the agent has to work with while it is awake. */
export type AgentState = {
  /** Its capabilities, used by writing and running code. */
  readonly code: CodeMode;
};

/**
 * The event that led to a wake: the name of its source, e.g. "workMail" or
 * "hooks.postReply", and its payload. A source that knows more about its
 * events (`serverEvents`) also gives their id, the W3C trace context they
 * were produced in, and when they happened.
 */
export type EventContext = {
  readonly name: string;
  readonly payload: unknown;
  /** The event's own id: a redelivered event has the same one. */
  readonly id?: string;
  /** Where the event was produced, so handling it joins that trace. */
  readonly traceparent?: string;
  /** When the event happened, ISO 8601. */
  readonly occurredAt?: string;
};

/** Everything an agent is given when it is woken. */
export type WakeContext = {
  /** What the agent is asked to do. */
  readonly request: string;
  readonly systemPrompt: string;
  readonly event: EventContext;
  readonly state: AgentState;
};

/**
 * Why a wake failed, when it is one a behavior treats apart: `budget`, it was
 * refused before it ran; `credits`, its payer ran out of AI credits;
 * `timed_out`, it ran out of time; `cancelled`, it was called off on purpose.
 * Any other failure has none.
 */
export type WakeFailure = 'budget' | 'credits' | 'timed_out' | 'cancelled';

export type Woke =
  | { readonly kind: 'done'; readonly reply: string }
  | {
      readonly kind: 'failed';
      readonly error: string;
      readonly reason?: WakeFailure;
    };

/** Something that can be woken to act, e.g. Claude Code. Anything implementing this can be an agent. */
export type Agent = {
  readonly wake: (wake: WakeContext) => Promise<Woke>;
};
