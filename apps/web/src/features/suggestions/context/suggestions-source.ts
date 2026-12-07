import type { Accessor, Component, JSX } from 'solid-js';
import type { Generation } from '../core/generation';
import type {
  Suggestion,
  SuggestionFeed,
  SuggestionTarget,
} from '../core/suggestion';

/** The person's feed and the writes they can make on it. */
export type SuggestionsSource = {
  /** The feed in the server's order, with its counts; undefined until loaded. */
  feed: Accessor<SuggestionFeed | undefined>;
  /** Nothing to show because loading failed. */
  failed: Accessor<boolean>;
  retry(): void;
  /** Read the feed again, after something outside it changed a suggestion. */
  refresh(): Promise<void>;
  /**
   * Take a suggestion up as the card showed it; a background prompt suggestion
   * starts running. `changed` means it was rewritten since: nothing was taken
   * up and the feed now holds the suggestion as it is.
   */
  accept(
    suggestion: Pick<Suggestion, 'id' | 'updatedAt'>
  ): Promise<'accepted' | 'changed'>;
  /** Turn a suggestion down; a run under way is stopped. */
  dismiss(id: string): Promise<void>;
  /** Stop a running suggestion's run and keep it: it is open again once the run stops. */
  stop(id: string): Promise<void>;
  /**
   * Take back a dismissal, or the person marking one done, within a few
   * minutes of it. Takes the suggestion as the row held it, so it shows open
   * even where the feed no longer lists it.
   */
  restore(suggestion: Suggestion): Promise<void>;
  /**
   * The person looked at the feed and is leaving it: what is proposed from
   * now on is new next time.
   */
  viewed(): void;
};

/** Whether suggestions are being looked for, and asking for a fresh run. */
export type GenerationSource = {
  /** Undefined until read, or where the server can't say. */
  generation: Accessor<Generation | undefined>;
  /**
   * Ask for a fresh run. Afterwards `generation` says what happened: it is
   * running, or it must wait until `regenerateAvailableAt`.
   */
  regenerate(): Promise<void>;
};

/** What the app does when a card's action is pressed. */
export type SuggestionActions = {
  /**
   * What the composer opens with for a prompt: the items it is about, attached
   * as chat attaches them, then the prompt. Never fails; an item that can't be
   * read in time is attached by id.
   */
  composerDraft(prompt: string, about: SuggestionTarget[]): Promise<string>;
  /** Open the agent composer with `draft` typed in, unsent. */
  openComposer(draft: string): Promise<void>;
  /** Open an item, or the part of it the suggestion is about. */
  openItem(target: SuggestionTarget): void;
  /** Open a reply draft a session wrote. */
  openDraft(draft: SuggestionTarget): void;
  /**
   * Open a routine suggestion's drafted routine for review before saving it.
   * Throws when the routine can't be found.
   */
  reviewRoutine(routineSuggestionId: string): void;
  /** Save a routine suggestion's drafted routine as a routine, switched on. */
  turnOnRoutine(routineSuggestionId: string): Promise<void>;
};

/**
 * The part of a card that reads the app's items, supplied by the host: this
 * feature knows a source only by its id.
 */
export type SuggestionItemParts = {
  /**
   * A source's icon and name: a quiet link when `onOpen` is given, else text
   * inside a row's line. `from` is who wrote, for a thread. Shows `fallback`
   * for an item the viewer can't read.
   */
  Source: Component<{
    target: SuggestionTarget;
    from?: string;
    fallback?: JSX.Element;
    onOpen?: () => void;
  }>;
};

/** The person's routines, as the For you page links to and switches them. */
export type RoutinesSource = {
  /** Routine ideas Macro drafted for them; undefined until known. */
  ideas: Accessor<number | undefined>;
  /** Their saved routines; undefined until known. */
  routines: Accessor<number | undefined>;
  /** Whether a saved routine is switched on; undefined while unknown. */
  enabled(routineId: string): boolean | undefined;
  /** Switch a saved routine on or off; rejects when the server refuses. */
  setEnabled(routineId: string, enabled: boolean): Promise<void>;
  /** Open the routines page, at one routine when given. */
  openRoutines(routineId?: string): void;
};
