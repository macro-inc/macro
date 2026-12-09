import type { AgentSessionNotificationKind } from '@service-notification/generated/schemas/agentSessionNotificationKind';
import type { NotificationPreset } from './channel-notification-settings';

/**
 * One agent session's notification settings, as notification ingress applies
 * them: each kind is on until the viewer turns it off for the session. A kind
 * off for the whole account stays off, and muting still silences everything.
 */

/** The kinds a user can turn on or off for a session, in menu order. */
export const AGENT_SESSION_NOTIFICATION_KINDS = [
  'agent_session_settled',
  'agent_session_waiting_for_input',
  'ping',
] as const satisfies readonly AgentSessionNotificationKind[];

/** The kinds each preset turns on; "Only when it needs me" leaves out turn ends. */
export const AGENT_SESSION_PRESET_KINDS: Record<
  Exclude<NotificationPreset, 'custom'>,
  readonly AgentSessionNotificationKind[]
> = {
  all: AGENT_SESSION_NOTIFICATION_KINDS,
  involving: ['agent_session_waiting_for_input', 'ping'],
  nothing: [],
};

/** The preset matching a session's enabled kinds, or custom when none does. */
export function agentSessionPresetFor(
  enabled: ReadonlySet<AgentSessionNotificationKind>
): NotificationPreset {
  for (const preset of ['all', 'involving', 'nothing'] as const) {
    const kinds = AGENT_SESSION_PRESET_KINDS[preset];
    if (
      kinds.length === enabled.size &&
      kinds.every((kind) => enabled.has(kind))
    ) {
      return preset;
    }
  }
  return 'custom';
}

/**
 * Whether to load the viewer's session settings. They are the account's own,
 * so not while signed out or while sign-in is still unknown, and only while a
 * caller can show them.
 */
export function shouldLoadAgentSessionSettings(state: {
  flagEnabled: boolean;
  authenticated: boolean | undefined;
  active: boolean;
}): boolean {
  return state.flagEnabled && state.authenticated === true && state.active;
}
