/** One eval case: an ask, the data an earlier step read, and what a good view holds. */
export interface Scenario {
  id: string;
  /** The user's message. */
  ask: string;
  /** Widget types a good answer uses; "none" when prose alone is right. */
  expected: string[];
  /** What the view must be faithful to, for the judge. */
  facts: string[];
  /** SDK reads the stubbed `macro` answers, by call path. */
  reads: Read[];
  /** The body of the earlier program's `main`, which made these reads. */
  fetch: string;
  /** The legacy-chat tool that read the data, and its arguments. */
  chatTool: string;
  chatArgs: Record<string, unknown>;
}

/**
 * A read the stub answers. `call` is the chain from `macro`, with a handle's
 * first argument in parentheses: `spreadsheets.byId("sht_1").rows`.
 */
export interface Read {
  call: string;
  label: string;
  value: unknown;
}

/** A tool as providers receive it. */
export interface ToolDefinition {
  name: string;
  description: string;
  parameters: Record<string, unknown>;
}

/** What `genui_eval_interface dump` prints. */
export interface Interface {
  offer: 'views' | 'generative-ui';
  session: { systemPrompt: string; tools: ToolDefinition[]; deferredTools: string[]; codeModeServerPrefix: string };
  chat: { systemPrompt: string; tools: ToolDefinition[]; deferredTools: string[] };
  presentViewSchema: unknown;
}

export interface ToolCall {
  id: string;
  name: string;
  args: Record<string, unknown>;
}

export interface ToolResult {
  callId: string;
  name: string;
  content: string;
  isError: boolean;
}

/** A provider's own assistant turn, replayed verbatim (thinking, signatures). */
export interface RawTurn {
  provider: Provider;
  data: unknown;
}

export type Message =
  | { role: 'user'; text: string[] }
  | { role: 'assistant'; text: string; calls: ToolCall[]; raw?: RawTurn }
  | { role: 'tool'; results: ToolResult[] };

export type Provider = 'anthropic' | 'openai' | 'google';

export interface Usage {
  inputTokens: number;
  outputTokens: number;
  cachedInputTokens: number;
  reasoningTokens?: number;
}

export interface Completion {
  text: string;
  calls: ToolCall[];
  raw: RawTurn;
  usage: Usage;
  latencyMs: number;
  stopReason: string;
}

export interface CompletionRequest {
  model: string;
  system: string;
  tools: ToolDefinition[];
  messages: Message[];
}

/** One `present` (session) or `DisplayResults` (chat) attempt. */
export interface ViewAttempt {
  round: number;
  raw: unknown;
  decoded: unknown | null;
  error: string | null;
}
