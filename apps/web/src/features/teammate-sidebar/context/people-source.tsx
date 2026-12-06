import type { ResultError } from '@core/util/result';
import type { Result } from 'neverthrow';
import { createContext, type ParentProps, useContext } from 'solid-js';
import type {
  Feeling,
  FeelingPoint,
  PeopleAct,
  PeopleChannel,
  PersonSummary,
} from '../core/people';

/**
 * Something notable they did, as the agent recorded it: the act, and what it
 * moved in how the agent feels. Everyday messages that moved nothing aren't
 * kept, so this is not every conversation. Once they are forgotten, only the
 * date and the act remain; a private one never shows its note.
 */
export type PersonInteraction = {
  readonly id: string;
  readonly at: string;
  /** Absent once forgotten, and on events recorded before channels were. */
  readonly channel?: PeopleChannel;
  /** One line; empty once forgotten, and for a private one. */
  readonly summary: string;
  readonly act: PeopleAct;
  /** What it moved; all zero for an act that moves nothing. */
  readonly moved: Feeling;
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
 * What a read of the agent's computer answers: the records, or why it can't
 * show them. `asleep`: the computer is asleep, and a read never wakes it.
 * `outdated`: its image or runtime predates this read. `notYet`: it has no
 * computer, is stopped, or the harness doesn't serve the read here (404),
 * which trying again won't change. `unavailable`: it didn't answer.
 */
export type PeopleRead<T> =
  | { readonly state: 'ready'; readonly value: T }
  | { readonly state: 'asleep' }
  | { readonly state: 'outdated' }
  | { readonly state: 'notYet' }
  | { readonly state: 'unavailable' };

export type PeopleReadResult<T> = Result<PeopleRead<T>, ResultError<string>[]>;

/**
 * Who an agent teammate knows. The records are the agent's own files,
 * committed and pushed with its state; the pane reads them live from its
 * computer, and Macro stores nothing from the read. Reads return what the
 * agent works out at that moment, the feeling included. A failed request is
 * an error; a computer that can't answer is a read.
 */
export type PeopleSource = {
  list: () => Promise<PeopleReadResult<readonly PersonSummary[]>>;
  /** `null` when the agent has no record of them. */
  card: (id: string) => Promise<PeopleReadResult<PersonCard | null>>;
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
