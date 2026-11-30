import { describe, expect, it } from 'vitest';
import {
  AGENT_SESSION_NOTIFICATION_KINDS,
  AGENT_SESSION_PRESET_KINDS,
  agentSessionPresetFor,
} from './agent-session-notification-settings';

describe('agentSessionPresetFor', () => {
  it('reads every preset back from its kinds', () => {
    for (const preset of ['all', 'involving', 'nothing'] as const) {
      expect(
        agentSessionPresetFor(new Set(AGENT_SESSION_PRESET_KINDS[preset]))
      ).toBe(preset);
    }
  });

  it('keeps questions and pings, without turn ends, for Only when it needs me', () => {
    expect(AGENT_SESSION_PRESET_KINDS.involving).toEqual([
      'agent_session_waiting_for_input',
      'ping',
    ]);
    expect(AGENT_SESSION_PRESET_KINDS.all).toEqual(
      AGENT_SESSION_NOTIFICATION_KINDS
    );
  });

  it('reads any other combination as custom', () => {
    expect(agentSessionPresetFor(new Set(['agent_session_settled']))).toBe(
      'custom'
    );
    expect(
      agentSessionPresetFor(new Set(['agent_session_settled', 'ping']))
    ).toBe('custom');
  });
});
