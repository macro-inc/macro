/**
 * Side decisions: one question to a model and its answer, with no tools, no
 * session and no coding agent. People's appraisals, a call's judge and its
 * ask-weigher use it. It goes through the same relay and gateways as a wake,
 * its span is a GenAI `chat` span with ids and counts only, and its cost is
 * spent on the same daily ledger.
 *
 * Side runs (`sideRuns`) are the one step past that: a short Pi session
 * with only the caller's tools, capped in turns and time, kept in memory.
 */
import type { AssistantMessage } from '@earendil-works/pi-ai';
import {
  type AgentSession,
  type ExtensionFactory,
  type ModelRuntime,
  SessionManager,
  type ToolDefinition,
} from '@earendil-works/pi-coding-agent';
import type { OpenSession } from '../agent/pi/index.ts';
import { type ModelChoice, modelName } from '../agent/pi/models.ts';
import { passthrough, type Trace } from '../agent/trace.ts';

export type SideCall = {
  readonly prompt: string;
  /** Replaces the model's system prompt; none by default. */
  readonly system?: string;
  readonly model: ModelChoice;
  readonly timeoutMs: number;
  /** What it decides, for the ledger and the span, e.g. `people.ask`. */
  readonly purpose: string;
};

/** Asks one question; its answer's text, or throws. */
export type Side = (call: SideCall) => Promise<string>;

const text = (message: AssistantMessage): string =>
  message.content
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('');

export const sideCalls = ({
  runtime,
  spend,
  trace = passthrough,
  now,
}: {
  readonly runtime: () => Promise<ModelRuntime>;
  /** Records a call's cost on the daily ledger (`budget.ts` `recordSpend`). */
  readonly spend: (entry: object) => Promise<void>;
  readonly trace?: Trace;
  /** Milliseconds since the epoch, for the message's timestamp. */
  readonly now: () => number;
}): Side => {
  let made: Promise<ModelRuntime> | undefined;
  return ({ prompt, system, model, timeoutMs, purpose }) =>
    trace(`chat ${modelName(model)}`, async (span) => {
      span.set('gen_ai.operation.name', 'chat');
      span.set('gen_ai.provider.name', model.provider);
      span.set('gen_ai.request.model', model.id);
      span.set('agent.side.purpose', purpose);
      made ??= runtime();
      const models = await made;
      const found = models.getModel(model.provider, model.id);
      if (found === undefined)
        throw new Error(`model_not_found: ${modelName(model)}`);
      const traceparent = span.traceparent();
      const answer = await models.completeSimple(
        found,
        {
          ...(system === undefined ? {} : { systemPrompt: system }),
          messages: [
            {
              role: 'user',
              content: [{ type: 'text', text: prompt }],
              timestamp: now(),
            },
          ],
        },
        {
          signal: AbortSignal.timeout(timeoutMs),
          ...(traceparent === undefined ? {} : { headers: { traceparent } }),
        }
      );
      span.set('gen_ai.usage.input_tokens', answer.usage.input);
      span.set('gen_ai.usage.output_tokens', answer.usage.output);
      span.set('gen_ai.usage.cache_read.input_tokens', answer.usage.cacheRead);
      span.set('gen_ai.response.finish_reasons', answer.stopReason);
      span.set('agent.cost_usd', answer.usage.cost.total);
      await spend({ event: purpose, cost_usd: answer.usage.cost.total });
      if (answer.stopReason === 'error' || answer.stopReason === 'aborted') {
        span.fail?.(answer.stopReason);
        throw new Error(
          `the model call ended with ${answer.stopReason}: ${answer.errorMessage ?? ''}`
        );
      }
      return text(answer);
    });
};

export type SideRunCall = {
  readonly system: string;
  readonly prompt: string;
  readonly model: ModelChoice;
  /** The run's only tools: none of Pi's own. */
  readonly tools: readonly ToolDefinition[];
  readonly timeoutMs: number;
  /** Most model calls; the run stops before the next. */
  readonly maxTurns: number;
  /** What it does, for the ledger, e.g. `captcha.fallback`. */
  readonly purpose: string;
  /** Most tokens one model answer may have: each request asks for no more. */
  readonly maxOutputTokens: number;
  /** Most tokens one request may send, estimated from its size: the run stops before a bigger one. */
  readonly inputCeilingTokens: number;
  /** Stops the run when it aborts. */
  readonly signal?: AbortSignal;
  /** The span its model calls join at the gateway. */
  readonly traceparent?: string;
};

/** How a side run ended: the model stopped, or a cap, the caller or the provider stopped it, or the day's budget never let it start. */
export type SideRunEnd =
  | 'overBudget'
  | 'finished'
  | 'turns'
  | 'inputCeiling'
  | 'timeout'
  | 'aborted'
  | 'providerError';

export type SideRunResult = {
  readonly end: SideRunEnd;
  readonly turns: number;
  readonly costUsd: number;
  /** False when the cost couldn't be written to the ledger. */
  readonly spent: boolean;
};

/** A short model run with the caller's tools; what it did is the tools' to say. */
export type SideRun = (call: SideRunCall) => Promise<SideRunResult>;

const lastAssistant = (session: AgentSession): AssistantMessage | undefined =>
  session.messages.findLast(
    (message): message is AssistantMessage => message.role === 'assistant'
  );

/** USD per million tokens, as Pi's model catalog has it. */
export type Price = {
  readonly input: number;
  readonly output: number;
  readonly cacheWrite: number;
};

/**
 * A request payload with its answer capped at `most` tokens, in whichever
 * provider's shape it has: Gemini's `generationConfig.maxOutputTokens`,
 * the Responses API's `max_output_tokens` (a payload with `input`), else
 * Messages' or Chat Completions' `max_tokens` / `max_completion_tokens`.
 */
const capOutput = (payload: unknown, most: number): unknown => {
  if (payload === null || typeof payload !== 'object') return payload;
  const fields = payload as Record<string, unknown>;
  const lower = (value: unknown): number =>
    typeof value === 'number' ? Math.min(value, most) : most;
  if ('contents' in fields) {
    const generation =
      fields.generationConfig !== null &&
      typeof fields.generationConfig === 'object'
        ? (fields.generationConfig as Record<string, unknown>)
        : {};
    return {
      ...fields,
      generationConfig: {
        ...generation,
        maxOutputTokens: lower(generation.maxOutputTokens),
      },
    };
  }
  if ('input' in fields)
    return { ...fields, max_output_tokens: lower(fields.max_output_tokens) };
  if ('max_completion_tokens' in fields)
    return {
      ...fields,
      max_completion_tokens: lower(fields.max_completion_tokens),
    };
  return { ...fields, max_tokens: lower(fields.max_tokens) };
};

/** A request's tokens, estimated from its size: about four characters each, rounded up. */
const estimatedTokens = (payload: unknown): number =>
  Math.ceil(JSON.stringify(payload ?? null).length / 4);

/**
 * Side runs: one Pi session each, held in memory and never written to a
 * file, with only the caller's tools, capped in turns, wall time, tokens
 * in and tokens out. Its worst case (turns times a turn at both token
 * caps, at the model's price) must fit in what the day has left before it
 * starts, and what it cost is spent on the daily ledger after, as a side
 * question's is.
 */
export const sideRuns = ({
  openSession,
  spend,
  room,
  price,
  cwd,
}: {
  readonly openSession: OpenSession;
  readonly spend: (entry: object) => Promise<void>;
  /** What the owner's day has left under its cap, in USD (`budget.ts` `dailyRoom`). */
  readonly room: () => Promise<number>;
  /** A model's price; undefined for one the catalog doesn't price, which never starts. */
  readonly price: (model: ModelChoice) => Promise<Price | undefined>;
  /** An empty directory: the session's tools never touch it. */
  readonly cwd: string;
}): SideRun => {
  return async (call) => {
    // Checked before anything starts, against what has finished: like a
    // wake's check (`budget.ts`), runs in flight can still take the day over.
    // Within a millionth of a dollar is room enough: the ledger sums floats.
    const priced = await price(call.model);
    const worstCaseUsd =
      priced === undefined
        ? Number.POSITIVE_INFINITY
        : (call.maxTurns *
            (call.inputCeilingTokens *
              Math.max(priced.input, priced.cacheWrite) +
              call.maxOutputTokens * priced.output)) /
          1_000_000;
    if ((await room()) + 1e-6 < worstCaseUsd)
      return { end: 'overBudget', turns: 0, costUsd: 0, spent: true };
    let turns = 0;
    let costUsd = 0;
    let stopped:
      | Exclude<SideRunEnd, 'finished' | 'providerError' | 'overBudget'>
      | undefined;
    let session: AgentSession | undefined;
    const stop = (why: NonNullable<typeof stopped>) => {
      stopped ??= why;
      void session?.abort();
    };
    const hooks: ExtensionFactory = (pi) => {
      pi.on('turn_start', () => {
        if (turns >= call.maxTurns) stop('turns');
      });
      // Every request asks for no more than the answer cap, and none bigger than the ceiling is sent.
      pi.on('before_provider_request', ({ payload }) => {
        if (estimatedTokens(payload) > call.inputCeilingTokens)
          stop('inputCeiling');
        return capOutput(payload, call.maxOutputTokens);
      });
      pi.on('before_provider_headers', ({ headers }) => {
        if (call.traceparent !== undefined)
          headers.traceparent = call.traceparent;
      });
      pi.on('message_end', ({ message }) => {
        if (message.role !== 'assistant') return undefined;
        costUsd += message.usage.cost.total;
        if (message.stopReason !== 'aborted') turns += 1;
        return undefined;
      });
    };
    const timer = setTimeout(() => stop('timeout'), call.timeoutMs);
    const aborted = () => stop('aborted');
    call.signal?.addEventListener('abort', aborted, { once: true });
    try {
      if (call.signal?.aborted) stop('aborted');
      session = await openSession({
        cwd,
        systemPrompt: call.system,
        model: call.model,
        sessionManager: SessionManager.inMemory(cwd),
        tools: call.tools,
        hooks,
      });
      if (stopped === undefined) await session.prompt(call.prompt);
      const end: SideRunEnd =
        stopped ??
        (lastAssistant(session)?.stopReason === 'error'
          ? 'providerError'
          : 'finished');
      // A ledger that can't be written never turns the run's result into a failure: it says so.
      const spent = await spend({
        event: call.purpose,
        cost_usd: costUsd,
      }).then(
        () => true,
        () => false
      );
      return { end, turns, costUsd, spent };
    } catch (error) {
      // What it spent before it failed still counts toward the day.
      await spend({ event: call.purpose, cost_usd: costUsd }).catch(
        () => undefined
      );
      throw error;
    } finally {
      clearTimeout(timer);
      call.signal?.removeEventListener('abort', aborted);
      try {
        await session?.dispose();
      } catch {
        // A session that can't be disposed holds nothing on disk.
      }
    }
  };
};
