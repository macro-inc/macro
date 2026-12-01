/**
 * Anthropic Messages API, as production calls it (`agent::model::anthropic`):
 * adaptive thinking with summarized display, tools verbatim, and the system
 * prompt and tools cached.
 */
import type { Completion, CompletionRequest, Message, ToolCall } from '../types';
import { postJson } from './http';

const MAX_TOKENS = 32_000;

function messages(history: Message[]) {
  return history.map((message) => {
    if (message.role === 'user') {
      return { role: 'user', content: message.text.map((text) => ({ type: 'text', text })) };
    }
    if (message.role === 'tool') {
      return {
        role: 'user',
        content: message.results.map((result) => ({
          type: 'tool_result',
          tool_use_id: result.callId,
          content: result.content,
          is_error: result.isError,
        })),
      };
    }
    if (message.raw?.provider === 'anthropic') return { role: 'assistant', content: message.raw.data };
    const content: unknown[] = [];
    if (message.text) content.push({ type: 'text', text: message.text });
    for (const call of message.calls) {
      content.push({ type: 'tool_use', id: call.id, name: call.name, input: call.args });
    }
    return { role: 'assistant', content };
  });
}

export async function complete(key: string, request: CompletionRequest): Promise<Completion> {
  const tools = request.tools.map((tool, index) => ({
    name: tool.name,
    description: tool.description,
    input_schema: tool.parameters,
    ...(index === request.tools.length - 1 ? { cache_control: { type: 'ephemeral' } } : {}),
  }));
  const body = {
    model: request.model,
    max_tokens: MAX_TOKENS,
    system: [{ type: 'text', text: request.system, cache_control: { type: 'ephemeral' } }],
    messages: messages(request.messages),
    tools,
    thinking: { type: 'adaptive', display: 'summarized' },
  };

  const { json, latencyMs } = await postJson(
    'https://api.anthropic.com/v1/messages',
    { 'x-api-key': key, 'anthropic-version': '2023-06-01' },
    body,
  );
  const content = json.content as { type: string; text?: string; id?: string; name?: string; input?: unknown }[];
  const calls: ToolCall[] = content
    .filter((block) => block.type === 'tool_use')
    .map((block) => ({ id: block.id ?? '', name: block.name ?? '', args: (block.input ?? {}) as Record<string, unknown> }));
  const usage = json.usage as Record<string, number>;
  return {
    text: content
      .filter((block) => block.type === 'text')
      .map((block) => block.text ?? '')
      .join(''),
    calls,
    raw: { provider: 'anthropic', data: content },
    usage: {
      inputTokens: (usage.input_tokens ?? 0) + (usage.cache_read_input_tokens ?? 0) + (usage.cache_creation_input_tokens ?? 0),
      outputTokens: usage.output_tokens ?? 0,
      cachedInputTokens: usage.cache_read_input_tokens ?? 0,
    },
    latencyMs,
    stopReason: String(json.stop_reason),
  };
}
