import { fetchWithToken } from '@core/util/fetchWithToken';
import { ThrownResultError } from '@core/util/result';
import { NOOP_SPAN, type Span, Telemetry } from '@macro-inc/observability';
import { chooseAgentMode } from '@queries/agents/mode-choice';
import { providerCredentialRejectedMessage } from '@queries/agents/probe-errors';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  agentHarnessServiceClient,
  PROVIDER_CREDENTIAL_REJECTED,
} from './client';

vi.mock('@core/constant/servers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/servers')>()),
  SERVER_HOSTS: { 'agent-harness': 'https://harness.example.com' },
  SYNC_SERVICE_HOSTS: { worker: 'https://sync.example.com' },
}));
vi.mock('@core/util/fetchWithToken', () => ({ fetchWithToken: vi.fn() }));

beforeEach(() => vi.clearAllMocks());

function errorHandler() {
  const handler = vi
    .mocked(fetchWithToken)
    .mock.calls.at(-1)?.[1]?.errorResponseHandler;
  if (!handler) throw new Error('Missing session error handler');
  return handler;
}

describe('session request errors', () => {
  it('explains repository access failures on create', async () => {
    await agentHarnessServiceClient.create({});
    const error = await errorHandler()(
      new Response('repository is not available to this user', { status: 403 })
    );
    expect(error.message).toContain('Connect GitHub to Macro');
  });

  it('preserves the service reason when a control request is rejected', async () => {
    await agentHarnessServiceClient.control('session-1', {
      type: 'setModel',
      model: 'missing',
    });
    const error = await errorHandler()(
      new Response('Model is unavailable.', { status: 422 })
    );
    expect(error.message).toBe('Model is unavailable.');
  });

  it('tells a stopped agent apart from a session the caller may not touch', async () => {
    await agentHarnessServiceClient.control('session-1', {
      type: 'prompt',
      prompt: 'hello',
    });
    const error = await errorHandler()(
      Response.json(
        {
          code: 'no_runtime_access',
          error:
            'This agent has stopped: its owner no longer has access to Studio Mac.',
        },
        { status: 403 }
      )
    );
    expect(error).toEqual({
      code: 'NO_RUNTIME_ACCESS',
      message:
        'This agent has stopped: its owner no longer has access to Studio Mac.',
    });

    const forbidden = await errorHandler()(
      new Response('forbidden', {
        status: 403,
        headers: { 'Content-Type': 'text/plain' },
      })
    );
    expect(forbidden.code).toBe('HTTP_ERROR');
  });

  it('does not display an HTML proxy error as a service message', async () => {
    await agentHarnessServiceClient.create({});
    const error = await errorHandler()(
      new Response('<html>upstream failure</html>', {
        status: 502,
        headers: { 'Content-Type': 'text/html' },
      })
    );
    expect(error.message).toBe('Agent request failed (HTTP 502).');
  });
});

describe('repository listing', () => {
  it("asks the harness for the caller's repositories", async () => {
    await agentHarnessServiceClient.listRepositories();
    expect(fetchWithToken).toHaveBeenCalledWith(
      'https://harness.example.com/agent-repositories',
      { method: 'GET' }
    );
  });

  it("asks the harness for one repository's branches", async () => {
    await agentHarnessServiceClient.listRepositoryBranches(
      'https://github.com/macro-inc/macro'
    );
    expect(fetchWithToken).toHaveBeenCalledWith(
      'https://harness.example.com/agent-repositories/branches?repoUrl=https%3A%2F%2Fgithub.com%2Fmacro-inc%2Fmacro',
      { method: 'GET' }
    );
  });
});

describe('provider probe errors', () => {
  const reconnect =
    'Cursor refused your connected API key. Reconnect Cursor in Settings with a personal or service-account Cursor API key.';

  it.each([
    [
      'model discovery',
      () => agentHarnessServiceClient.loadAgentModels({ harness: 'cursor' }),
    ],
    [
      'capability discovery',
      () =>
        agentHarnessServiceClient.discoverAgentCapabilities({
          harness: 'cursor',
        }),
    ],
  ])(
    'carries the reconnect message for a refused credential on %s',
    async (_, call) => {
      await call();
      const error = await errorHandler()(
        new Response(
          JSON.stringify({
            code: 'provider_credential_rejected',
            message: reconnect,
          }),
          { status: 409, headers: { 'Content-Type': 'application/json' } }
        )
      );
      expect(error).toEqual({
        code: PROVIDER_CREDENTIAL_REJECTED,
        message: reconnect,
      });
      expect(
        providerCredentialRejectedMessage(new ThrownResultError([error]))
      ).toBe(reconnect);
    }
  );

  it('keeps a disconnected runtime and other failures generic', async () => {
    await agentHarnessServiceClient.loadAgentModels({ harness: 'cursor' });
    const disconnected = await errorHandler()(
      new Response('the requested harness is disconnected', {
        status: 409,
        headers: { 'Content-Type': 'text/plain' },
      })
    );
    expect(disconnected.code).toBe('CONFLICT');
    const failed = await errorHandler()(
      new Response('model probe failed', { status: 502 })
    );
    expect(failed.code).toBe('HTTP_ERROR');
    expect(
      providerCredentialRejectedMessage(new ThrownResultError([failed]))
    ).toBeUndefined();
    expect(providerCredentialRejectedMessage(new Error('x'))).toBeUndefined();
  });
});

describe('Chat-or-Code choice', () => {
  // The choice's deadline, and what its span was given.
  let deadline: AbortController;
  let recorded: { attrs: Record<string, unknown>; errors: unknown[] };

  beforeEach(() => {
    deadline = new AbortController();
    vi.spyOn(AbortSignal, 'timeout').mockReturnValue(deadline.signal);
    recorded = { attrs: {}, errors: [] };
    const span = Object.assign(Object.create(NOOP_SPAN), {
      setAttr: (name: string, value: unknown) => {
        recorded.attrs[name] = value;
      },
      error: (cause: unknown) => {
        recorded.errors.push(cause);
      },
    });
    vi.spyOn(Telemetry, 'span').mockImplementation(((
      _name: string,
      operation: (span: Span) => Promise<unknown>
    ) => operation(span)) as typeof Telemetry.span);
  });
  afterEach(() => vi.restoreAllMocks());

  it('asks the harness about the prompt and returns its choice', async () => {
    vi.mocked(fetchWithToken).mockResolvedValueOnce(ok({ mode: 'code' }));

    await expect(chooseAgentMode('fix the build')).resolves.toBe('code');

    expect(fetchWithToken).toHaveBeenCalledExactlyOnceWith(
      'https://harness.example.com/agent-mode-choice',
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: '{"prompt":"fix the build"}',
        signal: deadline.signal,
      }
    );
    expect(recorded).toEqual({
      attrs: {
        'agent.mode_choice.outcome': 'code',
        'agent.mode_choice.fallback': false,
        'agent.mode_choice.timed_out': false,
      },
      errors: [],
    });
  });

  it('means Chat when the harness refuses', async () => {
    vi.mocked(fetchWithToken).mockResolvedValueOnce(
      err([{ code: 'SERVER_ERROR', message: 'unavailable' }])
    );

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(recorded).toEqual({
      attrs: {
        'agent.mode_choice.outcome': 'chat',
        'agent.mode_choice.fallback': true,
        'agent.mode_choice.timed_out': false,
      },
      errors: [],
    });
  });

  it('means Chat at the deadline and cancels a request that never settles', async () => {
    vi.mocked(fetchWithToken).mockReturnValueOnce(new Promise(() => {}));

    const choice = chooseAgentMode('fix the build');
    deadline.abort(new DOMException('timed out', 'TimeoutError'));

    await expect(choice).resolves.toBe('chat');
    expect(
      vi.mocked(fetchWithToken).mock.calls.at(-1)?.[1]?.signal?.aborted
    ).toBe(true);
    // A timeout is an outcome of the choice, not an error on its span.
    expect(recorded).toEqual({
      attrs: {
        'agent.mode_choice.outcome': 'chat',
        'agent.mode_choice.fallback': true,
        'agent.mode_choice.timed_out': true,
      },
      errors: [],
    });
  });

  it('means Chat when the request throws, and keeps the cause', async () => {
    const thrown = new Error('token read failed');
    vi.mocked(fetchWithToken).mockRejectedValueOnce(thrown);

    await expect(chooseAgentMode('fix the build')).resolves.toBe('chat');

    expect(recorded).toEqual({
      attrs: {
        'agent.mode_choice.outcome': 'chat',
        'agent.mode_choice.fallback': true,
        'agent.mode_choice.timed_out': false,
      },
      errors: [thrown],
    });
    // The error itself, not another with its message.
    expect(recorded.errors[0]).toBe(thrown);
  });
});
