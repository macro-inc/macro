import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it } from 'vitest';
import { createKeptAgentModels } from './kept-agent-model';

beforeEach(() => window.localStorage.clear());

describe('kept agent models', () => {
  it('moves a choice saved before channels onto its channel', () => {
    window.localStorage.setItem(
      'agents-view-kept-model-v1:user-a',
      JSON.stringify({ cursor: 'claude-opus-4-8', laptop: 'default' })
    );
    createRoot((dispose) => {
      const kept = createKeptAgentModels('user-a');
      expect(kept.model('cursor')).toBe('channel:opus');
      expect(kept.model('laptop')).toBe('default');
      dispose();
    });
  });

  it('keeps a pin saved with channels', () => {
    window.localStorage.setItem(
      'agents-view-kept-model-v2:user-a',
      JSON.stringify({ cursor: 'claude-opus-4-8' })
    );
    createRoot((dispose) => {
      expect(createKeptAgentModels('user-a').model('cursor')).toBe(
        'claude-opus-4-8'
      );
      dispose();
    });
  });
});
