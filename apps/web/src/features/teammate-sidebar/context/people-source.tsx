import { createContext, type ParentProps, useContext } from 'solid-js';
import type {
  ActName,
  FeelingPoint,
  Importance,
  PeopleChannel,
  PersonSummary,
} from '../core/people';

/**
 * One conversation, call or mail with them. When it was notable, the act the
 * agent recorded from it (which moved its feeling). Once they are forgotten,
 * only the date and the act remain.
 */
export type PersonInteraction = {
  readonly id: string;
  readonly at: string;
  /** Absent once forgotten. */
  readonly channel?: PeopleChannel;
  /** One line; empty once forgotten. */
  readonly summary: string;
  readonly act?: ActName;
  readonly importance?: Importance;
  /** Said where only the agent and they could see it. */
  readonly private: boolean;
};

/** The agent's own words about them, first person. */
export type PersonReflection = {
  readonly at: string;
  readonly text: string;
};

/** Everything the person view shows. */
export type PersonCard = PersonSummary & {
  readonly firstMet?: string;
  readonly interactionCount?: number;
  readonly forgottenAt?: string;
  readonly reflection?: PersonReflection;
  /** Newest first. */
  readonly interactions: readonly PersonInteraction[];
  /** The feeling over the last 90 days, oldest first. */
  readonly series: readonly FeelingPoint[];
};

/**
 * Who an agent teammate knows, read from the agent's own computer: the
 * records never live in Macro, and Macro only reads them. Reads return what
 * the agent works out at that moment, the feeling included.
 */
export type PeopleSource = {
  list: () => Promise<readonly PersonSummary[]>;
  /** Undefined when the agent has no record of them. */
  card: (id: string) => Promise<PersonCard | undefined>;
};

const PeopleSourceContext = createContext<PeopleSource>();

export function PeopleSourceProvider(
  props: ParentProps<{ source: PeopleSource }>
) {
  return (
    <PeopleSourceContext.Provider value={props.source}>
      {props.children}
    </PeopleSourceContext.Provider>
  );
}

export function usePeopleSource(): PeopleSource {
  const source = useContext(PeopleSourceContext);
  if (!source) throw new Error('The People pane needs a PeopleSourceProvider');
  return source;
}
