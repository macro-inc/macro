/**
 * The eval's arms: which brain runs a wake, on which model. A is today's
 * Claude Code; B, C and D are Pi on three providers. Each arm builds the
 * package's real brain with the real guards; the eval only measures it.
 */
import { query, type SDKMessage } from '@anthropic-ai/claude-agent-sdk';
import type { Agent } from '@macro-inc/muppet/core/agent';
import { agentClaude, type Query } from '../behavior/agent/claude.ts';
import type { Guard } from '../behavior/agent/guard.ts';
import type { Trace } from '../behavior/agent/trace.ts';
import type { Profile } from '../behavior/agent/wake.ts';
import { conversationsSource } from '../behavior/capabilities/chat/entry.ts';
import { claude } from '../behavior/context/children.ts';

export type ArmName = 'A' | 'B' | 'C' | 'D';

/**
 * What a run adds up about a wake, whichever brain ran it. Tokens follow
 * Anthropic's split: `input` excludes what was read from or written to the
 * cache, so a brain on another provider reports its uncached input there.
 */
export type Meter = {
  usage: {
    input: number;
    cacheRead: number;
    cacheWrite: number;
    output: number;
  };
  costUsd: number | undefined;
  turns: number | undefined;
};

export const emptyMeter = (): Meter => ({
  usage: { input: 0, cacheRead: 0, cacheWrite: 0, output: 0 },
  costUsd: undefined,
  turns: undefined,
});

/** Everything an arm's brain is built from, the same for every arm. */
export type BrainInputs = {
  readonly profile: Profile;
  readonly environment: () => Promise<
    Readonly<Record<string, string | undefined>>
  >;
  readonly guards: readonly Guard[];
  readonly record: (entry: object) => Promise<void>;
  readonly trace: Trace;
  readonly wakeId: () => string;
  readonly meter: Meter;
};

export type Arm = {
  readonly name: ArmName;
  readonly brain: 'claude-code' | 'pi';
  readonly model: string;
  /** The brain, or why this arm can't run yet. */
  readonly build: (
    inputs: BrainInputs
  ) => { readonly agent: Agent } | { readonly unavailable: string };
};

const usageOf = (message: SDKMessage): Meter['usage'] | undefined => {
  if (message.type !== 'result') return undefined;
  const usage = message.usage;
  return {
    input: usage.input_tokens,
    cacheRead: usage.cache_read_input_tokens ?? 0,
    cacheWrite: usage.cache_creation_input_tokens ?? 0,
    output: usage.output_tokens,
  };
};

/** The SDK's `query`, reading usage off its messages as they pass. */
export const metered =
  (run: Query, meter: Meter): Query =>
  (params) => ({
    [Symbol.asyncIterator]: async function* () {
      for await (const message of run(params)) {
        const usage = usageOf(message);
        if (usage !== undefined) meter.usage = usage;
        if (message.type === 'result') {
          meter.costUsd = message.total_cost_usd;
          meter.turns = message.num_turns;
        }
        yield message;
      }
    },
  });

const claudeCode =
  (model: string): Arm['build'] =>
  (inputs) => ({
    agent: agentClaude({
      query: metered(query, inputs.meter),
      claude,
      mcpServers: {},
      model,
      profile: () => inputs.profile,
      environment: inputs.environment,
      after: (milliseconds, run) => {
        const timer = setTimeout(run, milliseconds);
        return () => clearTimeout(timer);
      },
      guards: inputs.guards,
      wakeId: inputs.wakeId,
      trace: inputs.trace,
      // Nobody takes over the screen in the eval: desktop calls are always the agent's.
      screenDriver: async () => 'agent',
      // As the live agent: a reply's request lists its conversation's messages already.
      shownInRequest: [conversationsSource],
      record: inputs.record,
      // The eval has no status line to keep.
      status: {
        started: () => undefined,
        tool: () => undefined,
        ended: () => undefined,
      },
    }),
  });

/** Pi arrives with spec PR 5 (`agentPi`); until then its arms say so instead of running. */
const pi = (): Arm['build'] => () => ({
  unavailable: 'the Pi brain (agentPi, spec PR 5) is not in this package yet',
});

export const arms: readonly Arm[] = [
  {
    name: 'A',
    brain: 'claude-code',
    model: 'claude-sonnet-5-5',
    build: claudeCode('claude-sonnet-5-5'),
  },
  { name: 'B', brain: 'pi', model: 'anthropic/claude-sonnet-5-5', build: pi() },
  { name: 'C', brain: 'pi', model: 'openai/gpt-6.2-sol', build: pi() },
  { name: 'D', brain: 'pi', model: 'google/gemini-4-neon', build: pi() },
];
