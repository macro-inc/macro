import { isCoderHarness } from '@app/features/agents-view/core/agent-kind';
import { MACRO_HARNESS_NAME } from '@core/constant/macroAgent';
import type { CreateAgentParams } from '@queries/agents/agents';
import {
  type AgentModelTarget,
  buildAgentModelTargets,
} from '@queries/agents/models';
import type { LoadAgentModelsResponse } from '@service-agent-harness/generated/schemas';
import type { Harness } from '@service-storage/client';
import type { AgentMcpServers } from '@service-storage/generated/schemas/agentMcpServers';

/** A place an agent can be set to run, as the agent forms offer it. */
export type ConnectedHarness = {
  id: string;
  name: string;
  kind: 'builtin' | 'macrod';
  allowPermissionBypass: boolean;
  target: AgentModelTarget;
  connected?: boolean;
  /** A team's Macro computer rather than a machine someone paired. */
  computer?: boolean;
};

export type AgentShare = 'Private' | 'Team';
export type AgentChannelMode = 'all' | 'selected';

/** The model id a runtime lists for its own default choice (Claude Code's). */
export const DEFAULT_HARNESS_MODEL = 'default';

export const IN_MEMORY_HARNESS: ConnectedHarness = {
  id: 'in-memory',
  name: MACRO_HARNESS_NAME,
  kind: 'builtin',
  allowPermissionBypass: true,
  target: { harness: 'in-memory' },
};

/** The @tag an agent is mentioned by: lowercase letters, digits, `_` and `-`. */
export function slugAgentTag(value: string): string {
  return value
    .toLowerCase()
    .replace(/^@/, '')
    .replace(/[^a-z0-9_-]+/g, '-')
    .replace(/^-+|-+$/g, '');
}

/**
 * Everywhere the viewer can run an agent: Macro, Cursor once it is connected,
 * and each runnable machine or Macro computer.
 */
export function connectedHarnessesFor(
  cursorConnected: boolean,
  harnesses: readonly Harness[],
  stoppedLabel: string
): ConnectedHarness[] {
  return buildAgentModelTargets(cursorConnected, harnesses).map(
    (target): ConnectedHarness => {
      if (target.harness === 'in-memory') return IN_MEMORY_HARNESS;
      if (target.harness === 'cursor') {
        return {
          id: 'cursor',
          name: 'Cursor',
          kind: 'builtin',
          allowPermissionBypass: true,
          target,
        };
      }

      const harness = harnesses.find(
        (candidate) => candidate.id === target.harnessId
      );
      if (harness?.computer_id) {
        // A computer away is turned off; its agents start once it is on.
        return {
          id: harness.id,
          name: [harness.name, harness.connected ? undefined : stoppedLabel]
            .filter(Boolean)
            .join(' · '),
          kind: 'macrod',
          allowPermissionBypass: harness.allow_permission_bypass ?? false,
          target,
          connected: harness.connected,
          computer: true,
        };
      }
      return {
        id: target.harnessId ?? '',
        // Offline runtimes stay selectable: binding an agent to a machine
        // that is turned off is normal, and the label says what to expect.
        name: [
          harness?.name ?? 'macrod',
          harness?.shared_team_ids.length ? 'Team machine' : undefined,
          harness && !harness.connected ? 'Offline' : undefined,
        ]
          .filter(Boolean)
          .join(' · '),
        kind: 'macrod',
        allowPermissionBypass: harness?.allow_permission_bypass ?? false,
        target,
        connected: harness?.connected,
      };
    }
  );
}

/** The model a new agent starts on for a runtime, or '' while unknown. */
export function preferredModelIdFor(
  data: LoadAgentModelsResponse | undefined
): string {
  if (data?.status === 'unsupported') return DEFAULT_HARNESS_MODEL;
  if (data?.status !== 'available') return '';

  const current = data.currentModel;
  if (
    current &&
    (data.models.length === 0 ||
      data.models.some((model) => model.id === current))
  ) {
    return current;
  }
  return data.models[0]?.id ?? '';
}

/** Whether agents on this runtime are coding agents unless told otherwise. */
export function harnessCodes(harness: ConnectedHarness | undefined): boolean {
  return isCoderHarness(harness?.kind === 'macrod' ? 'macrod' : harness?.id);
}

/**
 * Whether the agent's sessions approve permission requests without asking:
 * always on a built-in runtime, and on a machine only when it allows the
 * bypass and the agent's owner chose it.
 */
export function autoAcceptsPermissions(
  harness: ConnectedHarness | undefined,
  chosen: boolean
): boolean {
  return (
    harness?.kind === 'builtin' ||
    (harness?.allowPermissionBypass === true && chosen)
  );
}

/** What an agent form holds when it is saved. */
export type AgentDraft = {
  avatarUrl?: string;
  name: string;
  tag: string;
  instructions: string;
  harness: ConnectedHarness | undefined;
  defaultModel: string;
  channelMode: AgentChannelMode;
  channelIds: string[];
  mcp: AgentMcpServers;
  teamId?: string;
  autoAcceptPermissions: boolean;
  isCoding: boolean;
};

/** Whether the draft has everything a save needs. */
export function agentDraftComplete(
  draft: Pick<
    AgentDraft,
    'name' | 'tag' | 'harness' | 'defaultModel' | 'channelMode' | 'channelIds'
  > & { mcp: AgentMcpServers; shareAllowed: boolean }
): boolean {
  return (
    draft.name.trim().length > 0 &&
    draft.tag.trim().length > 0 &&
    draft.harness !== undefined &&
    draft.defaultModel.length > 0 &&
    (draft.channelMode === 'all' || draft.channelIds.length > 0) &&
    (draft.mcp.scope === 'owner_connections' ||
      (draft.mcp.scope === 'selected' && draft.mcp.servers.length > 0)) &&
    draft.shareAllowed
  );
}

/** The create and update payload for a draft. */
export function agentSaveParams(draft: AgentDraft): CreateAgentParams {
  const harness = draft.harness;
  return {
    avatarUrl: draft.avatarUrl,
    channelIds: draft.channelMode === 'all' ? [] : draft.channelIds,
    channelScope: draft.channelMode,
    defaultModel: draft.defaultModel,
    handle: slugAgentTag(draft.tag),
    // Registered macrod harnesses send the 'macrod' slug plus their uuid;
    // built-ins keep sending their own slug with no harness id.
    harness: harness?.kind === 'macrod' ? 'macrod' : (harness?.id ?? ''),
    harnessId: harness?.kind === 'macrod' ? harness.id : undefined,
    name: draft.name.trim(),
    instructions: draft.instructions.trim(),
    // Always sent, flag or no flag, so an editor without the Connections
    // section never wipes a selection somebody else made.
    mcp: draft.mcp,
    teamId: draft.teamId,
    autoAcceptPermissions: draft.autoAcceptPermissions,
    isCoding: draft.isCoding,
  };
}
