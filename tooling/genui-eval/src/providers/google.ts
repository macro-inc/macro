/**
 * Gemini generateContent, as production calls it (`agent::model::gemini`):
 * tool schemas through `parametersJsonSchema`, thoughts included. A call the
 * eval wrote itself carries the documented placeholder thought signature.
 */
import type { Completion, CompletionRequest, Message, ToolCall } from '../types';
import { postJson } from './http';

interface Part {
  text?: string;
  thought?: boolean;
  thoughtSignature?: string;
  functionCall?: { id?: string; name: string; args?: Record<string, unknown> };
  functionResponse?: unknown;
}

function contents(history: Message[]) {
  return history.map((message) => {
    if (message.role === 'user') return { role: 'user', parts: message.text.map((text) => ({ text })) };
    if (message.role === 'tool') {
      return {
        role: 'user',
        parts: message.results.map((result) => {
          let response: unknown;
          try {
            response = JSON.parse(result.content);
          } catch {
            response = result.content;
          }
          const wrapped =
            response && typeof response === 'object' && !Array.isArray(response) && !result.isError
              ? response
              : result.isError
                ? { error: result.content }
                : { result: response };
          return { functionResponse: { name: result.name, response: wrapped } };
        }),
      };
    }
    if (message.raw?.provider === 'google') return { role: 'model', parts: message.raw.data };
    const parts: Part[] = [];
    if (message.text) parts.push({ text: message.text });
    for (const call of message.calls) {
      parts.push({
        functionCall: { name: call.name, args: call.args },
        thoughtSignature: 'skip_thought_signature_validator',
      });
    }
    return { role: 'model', parts };
  });
}

export async function complete(key: string, request: CompletionRequest): Promise<Completion> {
  const { json, latencyMs } = await postJson(
    `https://generativelanguage.googleapis.com/v1beta/models/${request.model}:generateContent`,
    { 'x-goog-api-key': key },
    {
      systemInstruction: { parts: [{ text: request.system }] },
      contents: contents(request.messages),
      tools: [
        {
          functionDeclarations: request.tools.map((tool) => ({
            name: tool.name,
            description: tool.description,
            parametersJsonSchema: tool.parameters,
          })),
        },
      ],
      generationConfig: { thinkingConfig: { includeThoughts: true } },
    },
  );
  const candidate = (json.candidates as { content?: { parts?: Part[] }; finishReason?: string }[] | undefined)?.[0];
  const parts = candidate?.content?.parts ?? [];
  const calls: ToolCall[] = parts
    .filter((part) => part.functionCall)
    .map((part, index) => ({
      id: part.functionCall?.id ?? `gemini-${Date.now()}-${index}`,
      name: part.functionCall?.name ?? '',
      args: part.functionCall?.args ?? {},
    }));
  const usage = (json.usageMetadata ?? {}) as Record<string, number>;
  return {
    text: parts
      .filter((part) => part.text && !part.thought)
      .map((part) => part.text)
      .join(''),
    calls,
    raw: { provider: 'google', data: parts },
    usage: {
      inputTokens: usage.promptTokenCount ?? 0,
      outputTokens: (usage.candidatesTokenCount ?? 0) + (usage.thoughtsTokenCount ?? 0),
      cachedInputTokens: usage.cachedContentTokenCount ?? 0,
      reasoningTokens: usage.thoughtsTokenCount,
    },
    latencyMs,
    stopReason: String(candidate?.finishReason ?? 'none'),
  };
}
