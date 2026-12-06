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
import { match } from 'ts-pattern';
import type { OpenSession } from '../agent/pi/index.ts';
import { type ModelChoice, modelName } from '../agent/pi/models.ts';
import type { ModelRole, Roles } from '../agent/roles.ts';
import { passthrough, type Trace } from '../agent/trace.ts';
import { currentWake } from '../agent/wakes.ts';
import { wakeHeader } from './wake-header.ts';

export type SideCall = {
  readonly prompt: string;
  /** Replaces the model's system prompt; none by default. */
  readonly system?: string;
  /** Which role's model answers (`agent/roles.ts`); side questions ask `quick`. */
  readonly role: ModelRole;
  readonly timeoutMs: number;
  /** What it decides, for the ledger and the span, e.g. `people.ask`. */
  readonly purpose: string;
  /**
   * What the answer decided, for the span: a label from the caller's own
   * fixed set (`join`, `stay_out`, `unreadable`) and, when the answer gives
   * one, a probability. Never the answer's words, which can quote what
   * people or pages wrote.
   */
  readonly outcome?: (answer: string) => SideOutcome;
};

/** What a side call decided, as its span records it. */
export type SideOutcome = {
  readonly label: string;
  readonly probability?: number;
};

/** Asks one question; its answer's text, or throws. */
export type Side = (call: SideCall) => Promise<string>;

const text = (message: AssistantMessage): string =>
  message.content
    .flatMap((block) => (block.type === 'text' ? [block.text] : []))
    .join('');

export const sideCalls = ({
  roles,
  runtime,
  spend,
  trace = passthrough,
  now,
  scriptWakeId,
}: {
  readonly roles: Pick<Roles, ModelRole>;
  readonly runtime: () => Promise<ModelRuntime>;
  /** Records a call's cost on the daily ledger (`budget.ts` `recordSpend`). */
  readonly spend: (entry: object) => Promise<void>;
  readonly trace?: Trace;
  /** The wake inherited by a capability script running in its own process. */
  readonly scriptWakeId?: string;
  /** Milliseconds since the epoch, for the message's timestamp. */
  readonly now: () => number;
}): Side => {
  let made: Promise<ModelRuntime> | undefined;
  return ({ prompt, system, role, timeoutMs, purpose, outcome }) => {
    const { model, thinking } = roles[role];
    return trace(`chat ${modelName(model)}`, async (span) => {
      span.set('gen_ai.operation.name', 'chat');
      span.set('gen_ai.provider.name', model.provider);
      span.set('gen_ai.request.model', model.id);
      span.set('agent.side.purpose', purpose);
      span.set('agent.role', role);
      span.set('agent.thinking', thinking);
      made ??= runtime();
      const models = await made;
      const found = models.getModel(model.provider, model.id);
      if (found === undefined)
        throw new Error(`model_not_found: ${modelName(model)}`);
      const traceparent = span.traceparent();
      const wakeId = currentWake() ?? scriptWakeId;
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
          // Pi's simple calls say "off" by asking for no reasoning.
          ...(thinking === 'off' ? {} : { reasoning: thinking }),
          headers: {
            ...(traceparent === undefined ? {} : { traceparent }),
            ...(wakeId === undefined ? {} : { [wakeHeader]: wakeId }),
          },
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
      const answered = text(answer);
      if (outcome !== undefined) {
        const decided = outcome(answered);
        span.set('agent.side.outcome', decided.label);
        if (decided.probability !== undefined)
          span.set('agent.side.outcome_probability', decided.probability);
      }
      return answered;
    });
  };
};

export type SideRunCall = {
  readonly system: string;
  readonly prompt: string;
  /**
   * Which role's model runs it (`agent/roles.ts`). Its thinking is always
   * off, whatever the role says: the answers are capped, and thinking would
   * share the cap.
   */
  readonly role: ModelRole;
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
  /** The role's model it ran on, `provider/id`. */
  readonly model: string;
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

/** A model as the catalog has it: its API, whose payload shape the output cap follows, and its price. */
export type Cataloged = { readonly api: string; readonly cost: Price };

const record = (value: unknown): Record<string, unknown> =>
  value !== null && typeof value === 'object'
    ? (value as Record<string, unknown>)
    : {};

const lower = (value: unknown, most: number): number =>
  typeof value === 'number' ? Math.min(value, most) : most;

/**
 * A request payload with its answer capped at `most` tokens, in its API's
 * own field; undefined for an API whose cap isn't known here, which never
 * runs uncapped.
 */
export const capOutput = (
  api: string,
  payload: unknown,
  most: number
): Record<string, unknown> | undefined => {
  const fields = record(payload);
  return match(api)
    .with('anthropic-messages', () => ({
      ...fields,
      max_tokens: lower(fields.max_tokens, most),
    }))
    .with('openai-responses', () => ({
      ...fields,
      max_output_tokens: lower(fields.max_output_tokens, most),
    }))
    .with('google-generative-ai', () => {
      const config = record(fields.config);
      return {
        ...fields,
        config: {
          ...config,
          maxOutputTokens: lower(config.maxOutputTokens, most),
        },
      };
    })
    .otherwise(() => undefined);
};

/** Tokens an image of unknown size is counted at: a large one, at the costliest provider's rate. */
const unknownImageTokens = 6_000;
/** What a request carries beyond its messages: the tool-use system prompt and the tools' schemas. */
const requestOverheadTokens = 1_000;

/**
 * An image's tokens at the costliest of the providers' rates: by area
 * (750 pixels a token), by 512-pixel tile (170 each, plus 85), or by
 * 768-pixel tile (258 each). Read from a PNG's header; any other image is
 * counted large.
 */
const imageTokensOf = (base64: string): number => {
  const bytes = Buffer.from(base64.slice(0, 64), 'base64');
  const png =
    bytes.length >= 24 &&
    bytes[0] === 0x89 &&
    bytes.toString('latin1', 1, 4) === 'PNG';
  if (!png) return unknownImageTokens;
  const width = bytes.readUInt32BE(16);
  const height = bytes.readUInt32BE(20);
  return Math.max(
    Math.ceil((width * height) / 750),
    85 + 170 * Math.ceil(width / 512) * Math.ceil(height / 512),
    258 * Math.ceil(width / 768) * Math.ceil(height / 768)
  );
};

/**
 * A request's input tokens, estimated from its size: each image by its
 * dimensions, other ASCII text at three characters a token, any other
 * character a token of its own, and the request's own overhead.
 */
export const estimatedTokens = (payload: unknown): number => {
  let imageTokens = 0;
  const text = JSON.stringify(payload ?? null, (key, value: unknown) => {
    // An image's bytes: a data URL, or base64 under a `data` key (Messages' and Gemini's shape).
    if (typeof value === 'string' && value.length > 1_000) {
      const base64 = value.startsWith('data:image/')
        ? value.slice(value.indexOf(',') + 1)
        : key === 'data' && /^[A-Za-z0-9+/=]+$/.test(value)
          ? value
          : undefined;
      if (base64 !== undefined) {
        imageTokens += imageTokensOf(base64);
        return '';
      }
    }
    return value;
  });
  let wide = 0;
  for (const character of text)
    if ((character.codePointAt(0) ?? 0) > 0x7f) wide += 1;
  return (
    Math.ceil((text.length - wide) / 3) +
    wide +
    imageTokens +
    requestOverheadTokens
  );
};

/**
 * Side runs: one Pi session each, held in memory and never written to a
 * file, with only the caller's tools, capped in turns, wall time, tokens
 * in and tokens out. Its worst case (turns times a turn at both token
 * caps, at the model's price) must fit in what the day has left before it
 * starts, and what it cost is spent on the daily ledger after, as a side
 * question's is.
 */
export const sideRuns = ({
  roles,
  openSession,
  spend,
  room,
  catalog,
  cwd,
}: {
  readonly roles: Pick<Roles, ModelRole>;
  readonly openSession: OpenSession;
  readonly spend: (entry: object) => Promise<void>;
  /** What the owner's day has left under its cap, in USD (`budget.ts` `dailyRoom`). */
  readonly room: () => Promise<number>;
  /** A model's API and price; undefined for one the catalog doesn't have, which never starts. */
  readonly catalog: (model: ModelChoice) => Promise<Cataloged | undefined>;
  /** An empty directory: the session's tools never touch it. */
  readonly cwd: string;
}): SideRun => {
  return async (call) => {
    // Checked before anything starts, against what has finished: like a
    // wake's check (`budget.ts`), runs in flight can still take the day over.
    // Within a millionth of a dollar is room enough: the ledger sums floats.
    const { model } = roles[call.role];
    const named = modelName(model);
    const cataloged = await catalog(model);
    if (
      cataloged === undefined ||
      capOutput(cataloged.api, {}, call.maxOutputTokens) === undefined
    )
      throw new Error(`side run: ${named} has no known price or output cap`);
    const { api, cost } = cataloged;
    const worstCaseUsd =
      (call.maxTurns *
        // Input at the dearest it can be billed: a long-lived cache write.
        (call.inputCeilingTokens * Math.max(cost.cacheWrite, 2 * cost.input) +
          call.maxOutputTokens * cost.output)) /
      1_000_000;
    if ((await room()) + 1e-6 < worstCaseUsd)
      return {
        model: named,
        end: 'overBudget',
        turns: 0,
        costUsd: 0,
        spent: true,
      };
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
        if (estimatedTokens(payload) > call.inputCeilingTokens) {
          stop('inputCeiling');
          // Never sent: the request fails here rather than go out over the ceiling.
          throw new Error('side run: request over its input ceiling');
        }
        return capOutput(api, payload, call.maxOutputTokens);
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
        model,
        sessionManager: SessionManager.inMemory(cwd),
        tools: call.tools,
        hooks,
        // Thinking would share the answer's token cap, and a capped answer can't hold it.
        thinking: 'off',
      });
      // A model that can't turn thinking off would spend its capped answers thinking: it never runs.
      if (session.thinkingLevel !== 'off')
        throw new Error(`side run: ${named} can't run with thinking off`);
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
      return { model: named, end, turns, costUsd, spent };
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
