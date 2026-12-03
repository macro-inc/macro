import type { TeamAgent } from '@service-auth/team-agents';
import {
  type Accessor,
  createContext,
  type JSX,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { TeammatePane } from '../core/panes';

/** An agent teammate still being invited: what the creator has so far. */
export type TeammateDraft = {
  name: string;
  role: string;
  face: JSX.Element;
};

/** Who the sidebar is about: an agent teammate, or one being invited. */
export type TeammateSubject =
  | { kind: 'agent'; agent: TeamAgent }
  | { kind: 'draft'; draft: TeammateDraft };

/** What the sidebar shows, about whom, and whether it is open. */
export type TeammateSidebarState = {
  /** The DM's agent teammate; undefined in any other conversation. */
  teammate: Accessor<TeamAgent | undefined>;
  /** The teammate the agent creator is inviting; undefined elsewhere. */
  draft: Accessor<TeammateDraft | undefined>;
  /** The harness of the teammate's computer the viewer may watch. */
  harnessId: Accessor<string | undefined>;
  /** The conversation the sidebar sits beside. */
  channelId: Accessor<string>;
  isOpen: Accessor<boolean>;
  setOpen: (open: boolean) => void;
  /**
   * The frame reports a pane too narrow to dock the sidebar: there it starts
   * hidden and opens only on request, whatever a wide pane remembers.
   */
  setNarrow: (narrow: boolean) => void;
  pane: Accessor<TeammatePane>;
  setPane: (pane: TeammatePane) => void;
};

/** The sidebar's subject, if it has one. */
export function teammateSubject(
  state: TeammateSidebarState | undefined
): TeammateSubject | undefined {
  const agent = state?.teammate();
  if (agent) return { kind: 'agent', agent };
  const draft = state?.draft();
  return draft ? { kind: 'draft', draft } : undefined;
}

const TeammateSidebarContext = createContext<TeammateSidebarState>();

export function TeammateSidebarStateProvider(
  props: ParentProps<{ value: TeammateSidebarState }>
) {
  return (
    <TeammateSidebarContext.Provider value={props.value}>
      {props.children}
    </TeammateSidebarContext.Provider>
  );
}

/** Undefined outside a conversation that can have the sidebar. */
export function useTeammateSidebar(): TeammateSidebarState | undefined {
  return useContext(TeammateSidebarContext);
}

export function useTeammateSidebarOrThrow(): TeammateSidebarState {
  const state = useContext(TeammateSidebarContext);
  if (!state) {
    throw new Error('Teammate sidebar parts must be inside its provider');
  }
  return state;
}
