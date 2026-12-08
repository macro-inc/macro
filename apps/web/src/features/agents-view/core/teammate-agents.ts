// The list's shape (badge, one line, fold after five, newest activity first)
// follows the personified agents list of #12978.
import { teamAgentRunState } from '@app/features/settings/core/team-agent-setup';
import { plainMessageLine } from '@core/util/plain-message-line';
import type { TeamAgent } from '@service-auth/team-agents';
import { match } from 'ts-pattern';

/** How many teammates the sidebar lists before folding the rest away. */
export const TEAMMATE_ROW_LIMIT = 5;

/** What one teammate's badge says. */
export type TeammatePresence =
  | 'working'
  | 'waiting'
  | 'online'
  | 'settingUp'
  | 'setupFailed'
  | 'offline'
  | 'noComputer';

/** The viewer's DM with a teammate, as the channel directory holds it. */
export type TeammateDm = {
  channelId: string;
  /** The teammate is typing there now. */
  typing: boolean;
  /** When the viewer last looked at the DM, as epoch millis. */
  viewedAt: number | undefined;
  latest?: { text: string; at: number; fromAgent: boolean };
};

export type TeammateRow = {
  agent: TeamAgent;
  dm: TeammateDm | undefined;
  presence: TeammatePresence;
  /** The live status line while working, else the newest DM line. */
  line: string;
  /** When the teammate last did something, for the order. */
  activityAt: number;
};

/**
 * Whether the row's face is dimmed: only while the teammate is away (offline,
 * or without a computer). Setting up, or a setup that failed, shows its face
 * as the sidebar does, with the badge and line saying the state.
 */
export function teammateFaceDimmed(presence: TeammatePresence): boolean {
  return presence === 'offline' || presence === 'noComputer';
}

/** Whether the badge says the teammate cannot answer now. */
export function teammateUnavailable(presence: TeammatePresence): boolean {
  return (
    presence === 'settingUp' ||
    presence === 'setupFailed' ||
    presence === 'offline' ||
    presence === 'noComputer'
  );
}

/**
 * The badge: whether its computer can run it, then whether it is working,
 * then whether its newest DM message is its own and unseen.
 */
export function teammatePresence(
  agent: Pick<TeamAgent, 'status' | 'computerId' | 'activity'>,
  dm: TeammateDm | undefined
): TeammatePresence {
  const run = teamAgentRunState(agent);
  if (run !== 'running' && !agent.computerId && run !== 'setting_up')
    return 'noComputer';
  return match(run)
    .returnType<TeammatePresence>()
    .with('setting_up', () => 'settingUp')
    .with('setup_failed', () => 'setupFailed')
    .with('offline', 'not_running', () => 'offline')
    .with('running', () => {
      if (agent.activity?.kind === 'working' || dm?.typing) return 'working';
      const latest = dm?.latest;
      if (latest?.fromAgent && latest.at > (dm?.viewedAt ?? 0))
        return 'waiting';
      return 'online';
    })
    .exhaustive();
}

/**
 * The row's second line: the live status line while working, else the
 * newest DM message (either side's), else what the teammate does.
 * `fallback` names the state when nothing else has words.
 */
export function teammateLine(
  agent: Pick<TeamAgent, 'activity' | 'jobDescription'>,
  dm: TeammateDm | undefined,
  presence: TeammatePresence,
  fallback: (presence: TeammatePresence) => string
): string {
  if (presence === 'working') {
    const live = agent.activity?.kind === 'working' ? agent.activity.line : '';
    return live.trim() || fallback(presence);
  }
  if (teammateUnavailable(presence)) return fallback(presence);
  const said = dm?.latest ? plainMessageLine(dm.latest.text) : '';
  return said || agent.jobDescription.trim() || fallback(presence);
}

function epoch(value: string | undefined | null): number {
  if (!value) return 0;
  const at = Date.parse(value);
  return Number.isFinite(at) ? at : 0;
}

/**
 * Only the agent teammates owned by `viewerId`. When `viewerId` is absent,
 * no teammates are returned.
 */
export function ownedTeammates(
  agents: readonly TeamAgent[],
  viewerId: string | undefined,
  ownerOf: (agent: TeamAgent) => string | undefined
): TeamAgent[] {
  if (!viewerId) return [];
  return agents.filter((agent) => ownerOf(agent) === viewerId);
}

/** Each teammate as a row, the most recently active first. */
export function teammateRows(
  agents: readonly TeamAgent[],
  dmOf: (agent: TeamAgent) => TeammateDm | undefined,
  fallback: (presence: TeammatePresence) => string
): TeammateRow[] {
  return agents
    .filter((agent) => agent.status !== 'released' || !!agent.computerId)
    .map((agent, index) => {
      const dm = dmOf(agent);
      const presence = teammatePresence(agent, dm);
      return {
        index,
        row: {
          agent,
          dm,
          presence,
          line: teammateLine(agent, dm, presence, fallback),
          activityAt: Math.max(
            epoch(agent.createdAt),
            epoch(agent.activity?.at),
            dm?.latest?.at ?? 0
          ),
        },
      };
    })
    .sort((a, b) => b.row.activityAt - a.row.activityAt || a.index - b.index)
    .map(({ row }) => row);
}

/** Teammates whose name contains the search. */
export function matchTeammates(
  rows: readonly TeammateRow[],
  search: string
): TeammateRow[] {
  const query = search.trim().toLocaleLowerCase();
  if (!query) return [...rows];
  return rows.filter((row) =>
    row.agent.name.toLocaleLowerCase().includes(query)
  );
}

/** The rows on show and how many wait behind "N more". */
export function foldTeammates<Row>(
  rows: readonly Row[],
  expanded: boolean,
  limit = TEAMMATE_ROW_LIMIT
): { shown: Row[]; hidden: number } {
  if (expanded || rows.length <= limit) return { shown: [...rows], hidden: 0 };
  return { shown: rows.slice(0, limit), hidden: rows.length - limit };
}

/** A query's status, as TanStack Query reports it. */
export type ReadStatus = 'pending' | 'error' | 'success';

/** Where the teammates list stands. */
export type TeammateListState = 'loading' | 'failed' | 'noTeam' | 'ready';

/**
 * Where the teammates list stands, from the viewer's team read and the
 * team's agents read. Without a team the agents read never runs, and a read
 * that never runs reports 'pending', so it counts only once there is a team.
 */
export function teammateListState(
  team: { status: ReadStatus; hasTeam: boolean },
  agents: ReadStatus
): TeammateListState {
  if (team.status === 'pending') return 'loading';
  if (!team.hasTeam) return team.status === 'error' ? 'failed' : 'noTeam';
  return match(agents)
    .returnType<TeammateListState>()
    .with('pending', () => 'loading')
    .with('error', () => 'failed')
    .with('success', () => 'ready')
    .exhaustive();
}

/** What the Agents tab's teammates section displays. */
export type TeammateSectionState =
  | 'hidden'
  | 'loading'
  | 'failed'
  | 'empty'
  | 'list';

/**
 * Whether the teammates section is shown and which body it renders.
 * Hidden while disabled, while searching with no matching owned teammates,
 * or when the viewer owns no teammates (and has no drafts) and cannot invite.
 */
export function teammateSectionState(input: {
  enabled: boolean;
  listState: TeammateListState;
  searching: boolean;
  rowCount: number;
  matchingCount: number;
  draftCount: number;
  canInvite: boolean;
}): TeammateSectionState {
  if (!input.enabled) return 'hidden';
  if (input.listState === 'loading')
    return input.searching ? 'hidden' : 'loading';
  if (input.listState === 'failed' && input.rowCount === 0)
    return input.searching ? 'hidden' : 'failed';
  if (input.searching) return input.matchingCount > 0 ? 'list' : 'hidden';
  if (input.rowCount === 0 && input.draftCount === 0)
    return input.canInvite ? 'empty' : 'hidden';
  return 'list';
}
