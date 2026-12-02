import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { chooseAgentMode } from './mode-choice';

const span = vi.hoisted(() => ({ setAttr: vi.fn() }));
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

/** The request's deadline, which a test aborts as the 3s passing would. */
function deadline() {
  const controller = new AbortController();
  vi.spyOn(AbortSignal, 'timeout').mockReturnValue(controller.signal);
  return controller;
}

beforeEach(() => vi.clearAllMocks());
afterEach(() => vi.restoreAllMocks());

describe('chooseAgentMode', () => {
  it("returns the service's choice", async () => {
    const { signal } = deadline();
    chooseMode.mockResolvedValue(ok({ mode: 'code' }));

    await expect(chooseAgentMode('fix the build')).resolves.toBe('code');

    expect(chooseMode).toHaveBeenCalledExactlyOnceWith('fix the build', signal);
    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.fallback',
      false
    );
  });

  it('means Chat when the service refuses', async () => {
    deadline();
    chooseMode.mockResolvedValue(
      err([{ code: 'SERVER_ERROR', message: 'unavailable' }])
    );

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.timed_out',
      false
    );
  });

  it('means Chat at the deadline, though the request never settles', async () => {
    const controller = deadline();
    chooseMode.mockReturnValue(new Promise(() => {}));

    const choice = chooseAgentMode('fix the build');
    controller.abort(new DOMException('timed out', 'TimeoutError'));

    await expect(choice).resolves.toBe('chat');
    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.timed_out',
      true
    );
  });

  it('means Chat when the request throws', async () => {
    deadline();
    chooseMode.mockRejectedValue(new Error('aborted before retry'));

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(span.setAttr).toHaveBeenCalledWith(
      'agent.mode_choice.fallback',
      true
    );
  });
});
