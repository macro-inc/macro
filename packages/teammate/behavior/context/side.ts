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
  /** The most it can cost (its turn cap times a turn's worst case): it starts only if the day has that much left. */
  readonly worstCaseUsd: number;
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

/**
 * Side runs: one Pi session each, held in memory and never written to a
 * file, with only the caller's tools, capped in turns and wall time. Its
 * cost is spent on the daily ledger, as a side question's is.
 */
export const sideRuns = ({
  openSession,
  spend,
  room,
  cwd,
}: {
  readonly openSession: OpenSession;
  readonly spend: (entry: object) => Promise<void>;
  /** What the owner's day has left under its cap, in USD (`budget.ts` `dailyRoom`). */
  readonly room: () => Promise<number>;
  /** An empty directory: the session's tools never touch it. */
  readonly cwd: string;
}): SideRun => {
  return async (call) => {
    // Checked before anything starts, against what has finished: like a
    // wake's check (`budget.ts`), runs in flight can still take the day over.
    // Within a millionth of a dollar is room enough: the ledger sums floats.
    if ((await room()) + 1e-6 < call.worstCaseUsd)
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
