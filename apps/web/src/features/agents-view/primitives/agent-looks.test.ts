import { createRoot } from 'solid-js';
import { beforeEach, describe, expect, it } from 'vitest';
import { createAgentLooks } from './agent-looks';

beforeEach(() => window.localStorage.clear());

describe('agent looks', () => {
  it('remembers a picked look per person across mounts', () => {
    createRoot((dispose) => {
      createAgentLooks('user-a').keep('scout', {
        colour: 'rose',
        background: 'orbit',
      });
      dispose();
    });

    createRoot((dispose) => {
      expect(createAgentLooks('user-a').look('scout')).toEqual({
        colour: 'rose',
        background: 'orbit',
      });
      expect(createAgentLooks('user-b').look('scout')).toBeUndefined();
      dispose();
    });
  });

  it('drops stored looks that are not ones the portrait can draw', () => {
    window.localStorage.setItem(
      'agents-view-agent-looks-v1:user-a',
      JSON.stringify({ scout: { colour: 'chartreuse', background: 'waves' } })
    );

    createRoot((dispose) => {
      expect(createAgentLooks('user-a').look('scout')).toBeUndefined();
      dispose();
    });
  });
});
