import { ThrownResultError } from '@core/util/result';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import type { RosterAgent } from '../core/roster';
import { composerModelTarget, createComposerModels } from './composer-models';

const discovery = vi.hoisted(() => ({
  target: undefined as (() => unknown) | undefined,
  enabled: undefined as (() => boolean) | undefined,
  query: {} as object,
}));

vi.mock('@core/constant/servers', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/constant/servers')>()),
  SERVER_HOSTS: { 'agent-harness': 'https://harness.example.com' },
  SYNC_SERVICE_HOSTS: { worker: 'https://sync.example.com' },
}));

vi.mock('@queries/agents/models', () => ({
  useAgentModelsQuery: (target: () => unknown, enabled: () => boolean) => {
    discovery.target = target;
    discovery.enabled = enabled;
    return discovery.query;
  },
}));

describe('composer model discovery', () => {
  it('uses runtime identities rather than bot ids to discover models', () => {
    expect(composerModelTarget({ harness: 'macro-inmem' })).toEqual({
      harness: 'in-memory',
    });
    expect(composerModelTarget({ harness: 'cursor' })).toEqual({
      harness: 'cursor',
    });
    expect(
      composerModelTarget({ harness: 'macrod', harnessId: 'paired-runtime' })
    ).toEqual({ harness: 'macrod', harnessId: 'paired-runtime' });
    expect(composerModelTarget({ harness: 'macrod' })).toBeUndefined();
    expect(composerModelTarget({ harness: 'sandbox' })).toBeUndefined();
    expect(composerModelTarget({ harness: 'macro-inmem' })).toEqual({
      harness: 'in-memory',
    });
  });

  it('switches discovery targets with the selected agent and skips disconnected runtimes without a remembered catalog', () => {
    createRoot((dispose) => {
      const [agent, setAgent] = createSignal<RosterAgent>({
        id: 'bot-one',
        name: 'One',
        handle: 'one',
        kind: 'coder',
        share: 'private',
        harness: 'cursor',
        runtime: { label: 'Cursor', connected: true },
      });
      createComposerModels(agent);
      expect(discovery.enabled?.()).toBe(true);
      expect(discovery.target?.()).toEqual({ harness: 'cursor' });
      setAgent({ ...agent(), harness: 'in-memory' });
      expect(discovery.target?.()).toEqual({ harness: 'in-memory' });
      setAgent({ ...agent(), harness: 'macrod', harnessId: 'paired-runtime' });
      expect(discovery.target?.()).toEqual({
        harness: 'macrod',
        harnessId: 'paired-runtime',
      });
      // A paired machine that is away still serves its last catalog.
      setAgent({ ...agent(), runtime: { label: 'Offline', connected: false } });
      expect(discovery.enabled?.()).toBe(true);
      expect(discovery.target?.()).toEqual({
        harness: 'macrod',
        harnessId: 'paired-runtime',
      });
      setAgent({ ...agent(), harness: 'cursor' });
      expect(discovery.enabled?.()).toBe(false);
      expect(discovery.target?.()).toEqual({
        harness: 'in-memory',
        harnessId: 'composer-idle',
      });
      dispose();
    });
  });

  it('does not read pending resource data and exposes discovered choices when ready', () => {
    createRoot((dispose) => {
      const [ready, setReady] = createSignal(false);
      const models = [{ id: 'runtime-model', name: 'Runtime model' }];
      discovery.query = {
        get isSuccess() {
          return ready();
        },
        get isPending() {
          return !ready();
        },
        get isError() {
          return false;
        },
        get data() {
          if (!ready()) throw new Error('Pending resource must not be read');
          return {
            models,
            currentModel: 'runtime-model',
            status: 'available',
          };
        },
      };
      const source = createComposerModels(() => ({
        id: 'bot',
        name: 'Agent',
        handle: 'agent',
        kind: 'coder',
        share: 'private',
        harness: 'cursor',
        runtime: { label: 'Cursor', connected: true },
      }));
      expect(source.models()).toEqual([]);
      expect(source.available()).toBe(false);
      expect(source.message()).toBe('Loading models…');
      setReady(true);
      expect(source.models()).toEqual(models);
      expect(source.available()).toBe(true);
      expect(source.currentModel()).toBe('runtime-model');
      dispose();
    });
  });

  it('shows the reconnect message when the provider refused the credential', () => {
    createRoot((dispose) => {
      const [error, setError] = createSignal<unknown>(new Error('boom'));
      discovery.query = {
        isSuccess: false,
        isPending: false,
        isError: true,
        get error() {
          return error();
        },
      };
      const source = createComposerModels(() => ({
        id: 'bot',
        name: 'Agent',
        handle: 'agent',
        kind: 'coder',
        share: 'private',
        harness: 'cursor',
        runtime: { label: 'Cursor', connected: true },
      }));
      expect(source.available()).toBe(false);
      expect(source.message()).toBe('Could not load models from this machine.');
      setError(
        new ThrownResultError([
          {
            code: 'PROVIDER_CREDENTIAL_REJECTED',
            message: 'Reconnect Cursor with a personal API key.',
          },
        ])
      );
      expect(source.message()).toBe(
        'Reconnect Cursor with a personal API key.'
      );
      dispose();
    });
  });

  it("serves an offline machine's remembered catalog without retiring choices, and replaces it once the machine is back", () => {
    const { dispose, refetch, setConnected } = createRoot((dispose) => {
      const models = [
        { id: 'opus[1m]', name: 'Opus (1M context)' },
        { id: 'sonnet', name: 'Sonnet' },
      ];
      const refetch = vi.fn(async () => ({}));
      discovery.query = {
        isSuccess: true,
        isPending: false,
        isError: false,
        refetch,
        data: {
          models,
          currentModel: 'sonnet',
          status: 'available',
          cachedAt: '2026-11-30T12:00:00Z',
        },
      };
      const [connected, setConnected] = createSignal(false);
      const source = createComposerModels(() => ({
        id: 'bot',
        name: 'Agent',
        handle: 'agent',
        kind: 'coder',
        share: 'private',
        harness: 'macrod',
        harnessId: 'paired-runtime',
        runtime: { label: 'Laptop', connected: connected() },
      }));
      expect(source.models()).toEqual(models);
      expect(source.cachedAt()).toBe('2026-11-30T12:00:00Z');
      expect(source.available()).toBe(false);
      return { dispose, refetch, setConnected };
    });
    expect(refetch).not.toHaveBeenCalled();
    setConnected(true);
    expect(refetch).toHaveBeenCalledTimes(1);
    // Staying connected asks nothing more, even while the last catalog stands.
    setConnected(true);
    expect(refetch).toHaveBeenCalledTimes(1);
    dispose();
  });

  it('asks a machine that comes back after an error, but not one connected from the start', () => {
    const { dispose, refetch, setConnected } = createRoot((dispose) => {
      const refetch = vi.fn(async () => ({}));
      discovery.query = {
        isSuccess: false,
        isPending: false,
        isError: true,
        error: new Error('the requested harness is disconnected'),
        refetch,
      };
      const [connected, setConnected] = createSignal(true);
      createComposerModels(() => ({
        id: 'bot',
        name: 'Agent',
        handle: 'agent',
        kind: 'coder',
        share: 'private',
        harness: 'macrod',
        harnessId: 'paired-runtime',
        runtime: { label: 'Laptop', connected: connected() },
      }));
      return { dispose, refetch, setConnected };
    });
    expect(refetch).not.toHaveBeenCalled();
    setConnected(false);
    setConnected(true);
    expect(refetch).toHaveBeenCalledTimes(1);
    dispose();
  });

  it('asks to connect an offline machine that never reported a catalog', () => {
    createRoot((dispose) => {
      discovery.query = {
        isSuccess: false,
        isPending: false,
        isError: true,
        error: new Error('the requested harness is disconnected'),
      };
      const source = createComposerModels(() => ({
        id: 'bot',
        name: 'Agent',
        handle: 'agent',
        kind: 'coder',
        share: 'private',
        harness: 'macrod',
        harnessId: 'paired-runtime',
        runtime: { label: 'Laptop', connected: false },
      }));
      expect(source.models()).toEqual([]);
      expect(source.message()).toBe('Connect the machine to load models.');
      dispose();
    });
  });
});
