/**
 * OpenAI Responses API, as production calls GPT reasoning models
 * (`agent::model::openai`): high effort, non-strict tools sent verbatim.
 * Nothing is stored, so reasoning is replayed from its encrypted content.
 */
import type { Completion, CompletionRequest, Message, ToolCall } from '../types';
import { postJson } from './http';

function input(history: Message[]) {
  const items: unknown[] = [];
  for (const message of history) {
    if (message.role === 'user') {
      items.push({ role: 'user', content: message.text.map((text) => ({ type: 'input_text', text })) });
    } else if (message.role === 'tool') {
      for (const result of message.results) {
        items.push({ type: 'function_call_output', call_id: result.callId, output: result.content });
      }
    } else if (message.raw?.provider === 'openai') {
      items.push(...(message.raw.data as unknown[]));
    } else {
      if (message.text) items.push({ role: 'assistant', content: [{ type: 'output_text', text: message.text }] });
      for (const call of message.calls) {
        items.push({ type: 'function_call', call_id: call.id, name: call.name, arguments: JSON.stringify(call.args) });
      }
    }
  }
  return items;
}

interface OutputItem {
  type: string;
  id?: string;
  call_id?: string;
  name?: string;
  arguments?: string;
  content?: { type: string; text?: string }[];
}

export async function complete(key: string, request: CompletionRequest): Promise<Completion> {
  const { json, latencyMs } = await postJson(
    'https://api.openai.com/v1/responses',
    { authorization: `Bearer ${key}` },
    {
      model: request.model,
      instructions: request.system,
      input: input(request.messages),
      tools: request.tools.map((tool) => ({
        type: 'function',
        name: tool.name,
        description: tool.description,
        parameters: tool.parameters,
        strict: false,
      })),
      reasoning: { effort: 'high' },
      store: false,
      include: ['reasoning.encrypted_content'],
    },
  );
  const output = json.output as OutputItem[];
  const calls: ToolCall[] = output
    .filter((item) => item.type === 'function_call')
    .map((item) => {
      let args: Record<string, unknown>;
      try {
        args = JSON.parse(item.arguments ?? '{}');
      } catch {
        args = { __unparsed: item.arguments };
      }
      return { id: item.call_id ?? '', name: item.name ?? '', args };
    });
  const text = output
    .filter((item) => item.type === 'message')
    .flatMap((item) => item.content ?? [])
    .filter((part) => part.type === 'output_text')
    .map((part) => part.text ?? '')
    .join('');
  // Nothing is stored server-side, so items other than reasoning replay without their ids.
  const replay = output.map((item) => {
    if (item.type === 'reasoning') return item;
    const { id: _id, ...rest } = item;
    return rest;
  });
  const usage = json.usage as {
    input_tokens: number;
    output_tokens: number;
    input_tokens_details?: { cached_tokens?: number };
    output_tokens_details?: { reasoning_tokens?: number };
  };
  return {
    text,
    calls,
    raw: { provider: 'openai', data: replay },
    usage: {
      inputTokens: usage.input_tokens,
      outputTokens: usage.output_tokens,
      cachedInputTokens: usage.input_tokens_details?.cached_tokens ?? 0,
      reasoningTokens: usage.output_tokens_details?.reasoning_tokens,
    },
    latencyMs,
    stopReason: String(json.status),
  };
}
