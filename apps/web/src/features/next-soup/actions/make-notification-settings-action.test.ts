import type { EntityData } from '@entity';
import type { AgentSessionNotificationSettingsState } from '@notifications/primitives/create-agent-session-notification-settings';
import { describe, expect, it, vi } from 'vitest';
import {
  type ChannelMenuSettings,
  notificationSettingsMenuFor,
} from './make-notification-settings-action';

const session = {
  type: 'agent_session',
  id: 's1',
  name: 'Fix flaky tests',
} as EntityData;

// A session's menu never reads a channel's settings.
const channelSettings = {
  enabled: () => true,
  pending: () => false,
  channel: () => {
    throw new Error('a session has no channel settings');
  },
  setChannelPreset: vi.fn(async () => true),
  setChannelKinds: vi.fn(async () => true),
  followSectionSettings: vi.fn(async () => true),
} satisfies ChannelMenuSettings;

function sessionSettings(enabled = true, loaded = true) {
  return {
    enabled: () => enabled,
    loaded: () => loaded,
    pending: () => false,
    session: () => ({
      enabled: new Set(['agent_session_waiting_for_input', 'ping'] as const),
      preset: 'involving' as const,
    }),
    setSessionKinds: vi.fn(async () => true),
    setSessionPreset: vi.fn(async () => true),
  } satisfies AgentSessionNotificationSettingsState;
}

describe('notificationSettingsMenuFor an agent session', () => {
  it('shows the session’s own choice and writes through its settings', () => {
    const settings = sessionSettings();
    const menu = notificationSettingsMenuFor(
      channelSettings,
      [session],
      settings
    );

    expect(menu?.subject).toBe('agent_session');
    expect(menu?.preset).toBe('involving');
    expect(menu?.targetName).toBe('Fix flaky tests');
    expect(menu?.disabled).toBe(false);

    menu?.onPreset('nothing');
    expect(settings.setSessionPreset).toHaveBeenCalledWith('s1', 'nothing');
  });

  it('can’t be changed before the stored settings load', () => {
    const menu = notificationSettingsMenuFor(
      channelSettings,
      [session],
      sessionSettings(true, false)
    );

    expect(menu?.disabled).toBe(true);
  });

  it('offers nothing with the flag off, without session settings, or for several rows', () => {
    expect(
      notificationSettingsMenuFor(
        channelSettings,
        [session],
        sessionSettings(false)
      )
    ).toBeUndefined();
    expect(
      notificationSettingsMenuFor(channelSettings, [session])
    ).toBeUndefined();
    expect(
      notificationSettingsMenuFor(
        channelSettings,
        [session, { ...session, id: 's2' } as EntityData],
        sessionSettings()
      )
    ).toBeUndefined();
  });
});
