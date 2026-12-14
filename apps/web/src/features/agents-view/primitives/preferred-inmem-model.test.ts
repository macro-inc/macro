import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createPreferredInmemModel } from './preferred-inmem-model';

beforeEach(() => window.localStorage.clear());

describe('preferred in-memory model', () => {
  it('remembers the last Models choice across composer mounts', () => {
    createRoot((dispose) => {
      const preferred = createPreferredInmemModel('user-a');
      preferred.remember('fireworks/kimi-k3');
      preferred.remember('fireworks/muse-glimmer-30b');
      expect(preferred.model()).toBe('fireworks/muse-glimmer-30b');
      dispose();
    });
    createRoot((dispose) => {
      expect(createPreferredInmemModel('user-a').model()).toBe(
        'fireworks/muse-glimmer-30b'
      );
      expect(createPreferredInmemModel('user-b').model()).toBeUndefined();
      dispose();
    });
  });

  it('restores a pin on a retired model as its replacement', () => {
    window.localStorage.setItem(
      'agents-view-inmem-model-v2:user-a',
      'openai/gpt-5.6-mini'
    );
    createRoot((dispose) => {
      expect(createPreferredInmemModel('user-a').model()).toBe(
        'openai/gpt-6-luna'
      );
      dispose();
    });
  });

  it('keeps a channel and a pin as they were picked', () => {
    createRoot((dispose) => {
      const preferred = createPreferredInmemModel('user-a');
      preferred.remember('channel:astra');
      dispose();
    });
    createRoot((dispose) => {
      expect(createPreferredInmemModel('user-a').model()).toBe('channel:astra');
      createPreferredInmemModel('user-a').remember('openai/gpt-6.3-astra');
      expect(createPreferredInmemModel('user-a').model()).toBe(
        'openai/gpt-6.3-astra'
      );
      dispose();
    });
  });

  it('moves a choice saved before channels onto its channel', () => {
    window.localStorage.setItem(
      'agents-view-inmem-model-v1:user-a',
      'openai/gpt-6-astra'
    );
    window.localStorage.setItem(
      'agents-view-inmem-model-v1:user-b',
      'fireworks/kimi-k3'
    );
    window.localStorage.setItem(
      'agents-view-inmem-model-v1:user-c',
      'anthropic/claude-haiku-4-5'
    );
    createRoot((dispose) => {
      expect(createPreferredInmemModel('user-a').model()).toBe('channel:astra');
      expect(createPreferredInmemModel('user-b').model()).toBe(
        'fireworks/kimi-k3'
      );
      expect(createPreferredInmemModel('user-c').model()).toBe('channel:haiku');
      dispose();
    });
  });

  it('ignores blank stored values', () => {
    window.localStorage.setItem('agents-view-inmem-model-v2:user-a', '  ');
    window.localStorage.setItem(
      'agents-view-inmem-model-v1:user-a',
      'openai/gpt-6-astra'
    );
    createRoot((dispose) => {
      expect(createPreferredInmemModel('user-a').model()).toBeUndefined();
      dispose();
    });
  });

  it('keeps working when storage cannot be written', () => {
    const write = vi
      .spyOn(Storage.prototype, 'setItem')
      .mockImplementation(() => {
        throw new Error('Storage unavailable');
      });
    createRoot((dispose) => {
      const preferred = createPreferredInmemModel('user-a');
      preferred.remember('fireworks/kimi-k3');
      expect(preferred.model()).toBe('fireworks/kimi-k3');
      dispose();
    });
    write.mockRestore();
  });
});
