import { describe, expect, it } from 'vitest';
import { deserializeToolCall } from './generated/tools/tool';

const RUN_ID = '0195d721-1730-7cda-a72e-855bec53411e';
const AGENT_ID = '0195d721-1730-7cda-a72e-855bec53411f';
const TURN_ID = '0195d721-1730-7cda-a72e-855bec534120';

describe('harness-injected acting_as tool call deserialization', () => {
  it('accepts owner and requester acting_as on Delegate and subagent tools without leaking acting_as', () => {
    for (const actor of ['owner', 'requester'] as const) {
      const delegate = deserializeToolCall({
        id: `delegate-${actor}`,
        name: 'Delegate',
        json: {
          acting_as: actor,
          title: 'Scan inbox and channels',
          task: 'Summarize unread inbox threads and channel updates.',
          mode: 'active',
          tier: 'hydrogen',
        },
      });
      const delegateData = delegate._unsafeUnwrap().data;
      expect(delegateData).toEqual({
        title: 'Scan inbox and channels',
        task: 'Summarize unread inbox threads and channel updates.',
        mode: 'active',
        tier: 'hydrogen',
      });
      expect('acting_as' in delegateData).toBe(false);

      const stopRun = deserializeToolCall({
        id: `stop-${actor}`,
        name: 'StopRun',
        json: { acting_as: actor, runId: RUN_ID },
      });
      const stopData = stopRun._unsafeUnwrap().data;
      expect(stopData).toEqual({ runId: RUN_ID });
      expect('acting_as' in stopData).toBe(false);

      const messageRun = deserializeToolCall({
        id: `message-${actor}`,
        name: 'MessageRun',
        json: {
          acting_as: actor,
          runId: RUN_ID,
          message: 'Also include calendar holds.',
        },
      });
      const messageData = messageRun._unsafeUnwrap().data;
      expect(messageData).toEqual({
        runId: RUN_ID,
        message: 'Also include calendar holds.',
      });
      expect('acting_as' in messageData).toBe(false);

      const readRun = deserializeToolCall({
        id: `read-${actor}`,
        name: 'ReadRun',
        json: { acting_as: actor, runId: RUN_ID },
      });
      const readData = readRun._unsafeUnwrap().data;
      expect(readData).toEqual({ runId: RUN_ID });
      expect('acting_as' in readData).toBe(false);

      const searchRuns = deserializeToolCall({
        id: `search-${actor}`,
        name: 'SearchRuns',
        json: { acting_as: actor, query: 'roadmap' },
      });
      const searchData = searchRuns._unsafeUnwrap().data;
      expect(searchData).toEqual({ query: 'roadmap' });
      expect('acting_as' in searchData).toBe(false);
    }
  });

  it('accepts acting_as on other strict and non-strict gated native tools without leaking acting_as', () => {
    for (const actor of ['owner', 'requester'] as const) {
      const createSession = deserializeToolCall({
        id: `create-session-${actor}`,
        name: 'CreateAgentSession',
        json: {
          acting_as: actor,
          agentId: AGENT_ID,
          prompt: 'Draft the release checklist.',
        },
      });
      const createSessionData = createSession._unsafeUnwrap().data;
      expect(createSessionData).toEqual({
        agentId: AGENT_ID,
        prompt: 'Draft the release checklist.',
      });
      expect('acting_as' in createSessionData).toBe(false);

      const generateImage = deserializeToolCall({
        id: `generate-image-${actor}`,
        name: 'GenerateImage',
        json: {
          acting_as: actor,
          prompt: 'Minimal architectural blueprint of a greenhouse',
        },
      });
      const generateImageData = generateImage._unsafeUnwrap().data;
      expect(generateImageData).toEqual({
        prompt: 'Minimal architectural blueprint of a greenhouse',
      });
      expect('acting_as' in generateImageData).toBe(false);

      const configureAgent = deserializeToolCall({
        id: `configure-agent-${actor}`,
        name: 'ConfigureAgent',
        json: {
          acting_as: actor,
          botId: AGENT_ID,
          instructions: 'Keep updates concise.',
        },
      });
      const configureAgentData = configureAgent._unsafeUnwrap().data;
      expect(configureAgentData).toEqual({
        botId: AGENT_ID,
        instructions: 'Keep updates concise.',
      });
      expect('acting_as' in configureAgentData).toBe(false);
    }
  });

  it('keeps acting_as intact on ExecuteCode which declares it explicitly', () => {
    for (const actor of ['owner', 'requester'] as const) {
      const parsed = deserializeToolCall({
        id: `exec-${actor}`,
        name: 'ExecuteCode',
        json: {
          acting_as: actor,
          turn_id: TURN_ID,
          source: 'return 1 + 1;',
        },
      });
      expect(parsed._unsafeUnwrap().data).toEqual({
        acting_as: actor,
        turn_id: TURN_ID,
        source: 'return 1 + 1;',
      });
    }
  });

  it('rejects invalid acting_as values and other unknown keys under .strict()', () => {
    for (const invalidActor of ['admin', 123, null, '']) {
      expect(
        deserializeToolCall({
          id: 'invalid-actor-delegate',
          name: 'Delegate',
          json: {
            acting_as: invalidActor,
            title: 'Scan inbox',
            task: 'Summarize unread inbox threads.',
            mode: 'active',
          },
        }).isErr()
      ).toBe(true);

      expect(
        deserializeToolCall({
          id: 'invalid-actor-stop',
          name: 'StopRun',
          json: { acting_as: invalidActor, runId: RUN_ID },
        }).isErr()
      ).toBe(true);
    }

    expect(
      deserializeToolCall({
        id: 'unknown-key-only',
        name: 'Delegate',
        json: {
          title: 'Scan inbox',
          task: 'Summarize unread inbox threads.',
          extraKey: 'nope',
        },
      }).isErr()
    ).toBe(true);

    expect(
      deserializeToolCall({
        id: 'unknown-key-with-actor',
        name: 'Delegate',
        json: {
          acting_as: 'owner',
          title: 'Scan inbox',
          task: 'Summarize unread inbox threads.',
          extraKey: 'nope',
        },
      }).isErr()
    ).toBe(true);
  });
});
