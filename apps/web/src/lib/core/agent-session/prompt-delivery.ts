/**
 * Prompts the harness answered as sent, followed until the log confirms them.
 *
 * "Sent" means the harness handed the prompt on, not that it was logged: a
 * harness held by no replica drops it, and nothing tells the tab. Its
 * speculation would then wait forever - the last message, its turn
 * `starting`, the session busy. Two things say it is lost: a later turn
 * confirmed (the runtime moved on without it), or the stall window passing
 * with nothing. Either way the speculation is retracted and the prompt is
 * handed back to the person as undelivered, to send again or dismiss. One
 * the log confirms after all, late, stops being undelivered.
 */

import { fireAndForget } from '@core/util/fireAndForget';
import type {
  FoldedMessage,
  FoldedStreamEvent,
} from '@service-agent-fold/generated/types';
import type { AgentAction } from '@service-agent-harness/generated/schemas';
import {
  messagesOf,
  PROMPT_STALL_MS,
  type PromptTrace,
} from './prompt-telemetry';

/**
 * A prompt this tab sent that the harness answered as sent but the log never
 * confirmed. Its speculation is retracted; this is what is left to show the
 * person, and to send again.
 */
export type UndeliveredPrompt = {
  /** The id the harness accepted it under. */
  actionId: string;
  /** What was sent. */
  action: AgentAction;
  /** The bubble it showed as while it waited, when the fold had folded it. */
  message: FoldedMessage | undefined;
};

export type UndeliveredListener = (
  prompts: readonly UndeliveredPrompt[]
) => void;

/** What delivery tracking needs from the session it follows. */
export type DeliverySession = {
  /**
   * The fold as it stands after every input pushed so far; no messages
   * before a snapshot has opened it.
   */
  snapshot: () => Promise<{ messages: FoldedMessage[] }>;
  /** Refetch the log and fold it; resolves even when the fetch fails. */
  refresh: () => Promise<void>;
  /** Take a speculation back at once, even while a refetch is out. */
  retract: (actionId: string) => Promise<void>;
  /** The session was released: nothing is shown any more. */
  closed: () => boolean;
};

/** A prompt answered as sent, waiting for the log to confirm it. */
type AwaitedPrompt = {
  actionId: string;
  action: AgentAction;
  /**
   * The newest turn the log had confirmed when the prompt was folded: the
   * turn before its own. Unknown until the fold shows the prompt, which is
   * later than the POST's answer while a load or refetch holds inputs back.
   */
  baseline: number | undefined;
  /** The prompt as the fold last showed it, still pending. */
  message: FoldedMessage | undefined;
  timer: ReturnType<typeof setTimeout>;
  trace: PromptTrace | undefined;
};

/** How long the final reread of the log may hold up giving a prompt up. */
const REREAD_MAX_MS = 10_000;

/** Whether the log has confirmed the row sent under `actionId`. */
function confirms(messages: FoldedMessage[], actionId: string): boolean {
  return messages.some(
    (message) => !message.pending && message.requestId === actionId
  );
}

/**
 * Every part is a control. The fold gives a model change or a stop its own
 * turn number, but it rides alongside turns rather than being one, so it
 * says nothing about whether the runtime moved on.
 */
function isControl(message: FoldedMessage): boolean {
  return message.parts.every((part) => part.kind === 'control');
}

export class PromptDelivery {
  readonly #session: DeliverySession;
  readonly #awaited = new Set<AwaitedPrompt>();
  #undelivered: readonly UndeliveredPrompt[] = [];
  readonly #listeners = new Set<UndeliveredListener>();

  constructor(session: DeliverySession) {
    this.#session = session;
  }

  /**
   * Follow a prompt the harness answered as sent under `actionId`. Starts
   * from the fold as it stands, so a confirmation that raced the POST's
   * answer is already counted.
   */
  async follow(
    actionId: string,
    action: AgentAction,
    trace: PromptTrace | undefined
  ): Promise<void> {
    const { messages } = await this.#session.snapshot();
    if (this.#session.closed() || confirms(messages, actionId)) return;

    const awaited: AwaitedPrompt = {
      actionId,
      action,
      baseline: undefined,
      message: undefined,
      trace,
      timer: setTimeout(
        () => fireAndForget(this.#giveUp(awaited), 'agent-session'),
        PROMPT_STALL_MS
      ),
    };
    this.#awaited.add(awaited);
    this.#observe(awaited, messages);
  }

  /**
   * Settle followed prompts against fold events: confirmed, they are done; a
   * later turn confirmed instead, they are lost.
   */
  observe(events: FoldedStreamEvent[]): void {
    if (this.#awaited.size === 0 && this.#undelivered.length === 0) return;
    const messages = events.flatMap(messagesOf);
    if (messages.length === 0) return;

    const delivered = this.#undelivered.filter((prompt) =>
      confirms(messages, prompt.actionId)
    );
    if (delivered.length > 0) {
      this.#set(
        this.#undelivered.filter((prompt) => !delivered.includes(prompt))
      );
    }
    for (const awaited of [...this.#awaited]) this.#observe(awaited, messages);
  }

  #observe(awaited: AwaitedPrompt, messages: FoldedMessage[]): void {
    // Its own confirmation first: the batch that confirms the prompt can
    // carry its turn's reply too.
    if (confirms(messages, awaited.actionId)) {
      this.#stop(awaited);
      return;
    }

    const later = messages.some(
      (message) =>
        awaited.baseline !== undefined &&
        !message.pending &&
        !isControl(message) &&
        message.turn > awaited.baseline
    );
    if (later) {
      fireAndForget(this.#giveUp(awaited), 'agent-session');
      return;
    }

    const shown = messages.find(
      (message) => message.pending && message.requestId === awaited.actionId
    );
    if (!shown) return;
    awaited.message = shown;
    // A rebase moves the prompt after whatever was confirmed first, so only
    // where it was first folded says which turns came after it.
    awaited.baseline ??= shown.turn - 1;
  }

  #stop(awaited: AwaitedPrompt): void {
    clearTimeout(awaited.timer);
    this.#awaited.delete(awaited);
  }

  /**
   * Retract a prompt the log will not confirm, and hand it back as
   * undelivered. The log is read again first, since the live feed can miss
   * the row, and the fold checked once more after the retraction, since a
   * confirmation can land while either is on its way.
   */
  async #giveUp(awaited: AwaitedPrompt): Promise<void> {
    if (!this.#awaited.has(awaited)) return;
    this.#stop(awaited);

    // Bounded: a reread that never answers must not hold the turn open in
    // the prompt's place. A confirmation it brings late clears the row.
    let bound: ReturnType<typeof setTimeout> | undefined;
    await Promise.race([
      this.#session.refresh(),
      new Promise((resolve) => {
        bound = setTimeout(resolve, REREAD_MAX_MS);
      }),
    ]);
    clearTimeout(bound);
    if (this.#session.closed()) return;

    await this.#session.retract(awaited.actionId);
    const { messages } = await this.#session.snapshot();
    if (this.#session.closed() || confirms(messages, awaited.actionId)) return;

    awaited.trace?.end('undelivered');
    this.#set([
      ...this.#undelivered,
      {
        actionId: awaited.actionId,
        action: awaited.action,
        message: awaited.message,
      },
    ]);
  }

  #set(prompts: readonly UndeliveredPrompt[]): void {
    this.#undelivered = prompts;
    for (const listener of this.#listeners) listener(prompts);
  }

  /**
   * Prompts given up on, in the order they were. The listener is called at
   * once with the current list, and again whenever it changes.
   */
  subscribe(listener: UndeliveredListener): () => void {
    this.#listeners.add(listener);
    listener(this.#undelivered);
    return () => {
      this.#listeners.delete(listener);
    };
  }

  /** Stop showing an undelivered prompt: dismissed, or being sent again. */
  dismiss(actionId: string): void {
    const remaining = this.#undelivered.filter(
      (prompt) => prompt.actionId !== actionId
    );
    if (remaining.length !== this.#undelivered.length) this.#set(remaining);
  }

  /**
   * Show an undelivered prompt again: sending it again failed. Not if the log
   * confirmed it meanwhile - it was delivered after all.
   */
  async restore(prompt: UndeliveredPrompt): Promise<void> {
    const { messages } = await this.#session.snapshot();
    if (this.#session.closed() || confirms(messages, prompt.actionId)) return;
    if (this.#undelivered.some((shown) => shown.actionId === prompt.actionId))
      return;
    this.#set([...this.#undelivered, prompt]);
  }

  release(): void {
    for (const awaited of this.#awaited) clearTimeout(awaited.timer);
    this.#awaited.clear();
    this.#listeners.clear();
  }
}
