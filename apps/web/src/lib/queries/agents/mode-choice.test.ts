import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { chooseAgentMode } from './mode-choice';

const span = vi.hoisted(() => ({ setAttr: vi.fn(), error: vi.fn() }));
vi.mock('@macro-inc/observability', () => ({
  Telemetry: {
    span: vi.fn(
      async (
        _name: string,
        operation: (value: typeof span) => Promise<unknown>
      ) => operation(span)
    ),
  },
}));

vi.mock('@service-agent-harness/client', () => ({
  agentHarnessServiceClient: { chooseMode: vi.fn() },
}));

const chooseMode = vi.mocked(agentHarnessServiceClient.chooseMode);

beforeEach(() => vi.clearAllMocks());
afterEach(() => vi.restoreAllMocks());

describe('chooseAgentMode', () => {
  it("returns the service's choice", async () => {
    const { signal } = new AbortController();
    vi.spyOn(AbortSignal, 'timeout').mockReturnValue(signal);
    chooseMode.mockResolvedValue(ok({ mode: 'code' }));

    await expect(chooseAgentMode('fix the build')).resolves.toBe('code');

    expect(chooseMode).toHaveBeenCalledExactlyOnceWith('fix the build', signal);
    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.fallback',
      false
    );
  });

  it('means Chat when the service refuses', async () => {
    vi.spyOn(AbortSignal, 'timeout').mockReturnValue(
      new AbortController().signal
    );
    chooseMode.mockResolvedValue(
      err([{ code: 'SERVER_ERROR', message: 'unavailable' }])
    );

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.timed_out',
      false
    );
    expect(span.error).not.toHaveBeenCalled();
  });

  it('means Chat at the deadline, though the request never settles', async () => {
    const controller = new AbortController();
    vi.spyOn(AbortSignal, 'timeout').mockReturnValue(controller.signal);
    chooseMode.mockReturnValue(new Promise(() => {}));

    const choice = chooseAgentMode('fix the build');
    controller.abort(new DOMException('timed out', 'TimeoutError'));

    await expect(choice).resolves.toBe('chat');
    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.timed_out',
      true
    );
    expect(span.error).not.toHaveBeenCalled();
  });

  it('means Chat when the request throws, and keeps the cause', async () => {
    vi.spyOn(AbortSignal, 'timeout').mockReturnValue(
      new AbortController().signal
    );
    const thrown = new Error('token read failed');
    chooseMode.mockRejectedValue(thrown);

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.fallback',
      true
    );
    expect(span.error).toHaveBeenCalledExactlyOnceWith(thrown);
  });
});
