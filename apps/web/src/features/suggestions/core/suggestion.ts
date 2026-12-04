import type { EntityAppearance } from '../../entity-appearance/core/appearance';

/** An item a suggestion is about or produced, or a part of one such as a message. */
export type SuggestionTarget = {
  entityType: string;
  entityId: string;
  partId?: string;
};

/** A background run: the hidden agent session doing the work. */
export type SuggestionRun = {
  sessionId: string;
  startedAt: string;
  /** Asked to stop and not yet stopped: the row says it is stopping. */
  stopping: boolean;
  /** The one line the run wrote saying what it did and what it sent; absent until it writes one. */
  report?: string;
};

export type SuggestionCategory =
  | 'important'
  | 'revisit'
  | 'save_money'
  | 'make_money';

export type EntityAction = 'reply' | 'review' | 'follow_up';

/** How a routine suggestion's drafted routine reads on its card. */
export type RoutineText = {
  /** What it does, with the values AI picked marked. */
  sentence: { text: string; picked: boolean }[];
  /** When it runs, e.g. "Fridays at 9:00 AM". */
  when: string;
};

export type SuggestionKind =
  | { kind: 'prompt'; runMode: 'composer'; prompt: string }
  | {
      kind: 'prompt';
      runMode: 'background';
      prompt: string;
      /** What the run will post or send, and where; absent when nothing. */
      sends?: string;
      run?: SuggestionRun;
    }
  | {
      kind: 'entity';
      action: EntityAction;
      /**
       * A reply draft a session wrote: the thread, with the draft as its
       * part, and the start of the draft's text.
       */
      draft?: SuggestionTarget & { preview?: string };
      /** A reply suggestion's: who wrote the message still unanswered. */
      from?: string;
      /** A reply suggestion's: when that message came. */
      waitingSince?: string;
    }
  | {
      kind: 'routine';
      routineSuggestionId: string;
      /** How its drafted routine reads; absent once the routine is gone. */
      routine?: RoutineText;
    };

/**
 * Where a suggestion's card is, as the server says:
 * - `open`: waiting for the person.
 * - `running`: its background run is under way.
 * - `failed`: its last background run failed; Run tries again.
 * - `done`: finished: nothing more to do here.
 */
export type SuggestionStatus = 'open' | 'running' | 'failed' | 'done';

/** A section of the person's work that suggestions are sorted into, such as Security or Hiring. */
export type Topic = {
  /** The same from one generation to the next. */
  key: string;
  name: string;
};

/** One proactive suggestion for the person, as the feed shows it. */
export type Suggestion = SuggestionKind & {
  id: string;
  title: string;
  summary: string;
  /** 0 to 100. */
  importance: number;
  categories: SuggestionCategory[];
  status: SuggestionStatus;
  /** Proposed since the person last opened their feed. */
  isNew: boolean;
  createdAt: string;
  /** When its state last changed: for a done suggestion, when it finished. */
  stateChangedAt: string;
  /** When it was last written; accepting sends it back, so a card can't take up text it never showed. */
  updatedAt: string;
  about: SuggestionTarget[];
  /** The section it is in; absent for one that stands alone. */
  topic?: Topic;
  /** The icon and colour its generation picked for what it is about; absent, its kind's are shown. */
  appearance?: EntityAppearance;
  /** What a finished suggestion left to open; absent until it settled. */
  result?: SuggestionTarget;
};

/** How many of the person's shown suggestions have each status. */
export type FeedCounts = Record<SuggestionStatus, number>;

/**
 * The person's feed as the server ordered it: what waits or runs, best
 * first, then what finished in the last day.
 */
export type SuggestionFeed = {
  suggestions: Suggestion[];
  counts: FeedCounts;
  /** The topics of the suggestions that wait or run. */
  topics: Topic[];
};

/**
 * Whether taking a suggestion up is what finishes it. Not a background
 * prompt, which starts its run, a routine, which is saved, or a reply, which
 * the server keeps open until the person replies on its item.
 */
export function doneWhenTakenUp(suggestion: Suggestion): boolean {
  if (suggestion.kind === 'entity') return suggestion.action !== 'reply';

  return suggestion.kind === 'prompt' && suggestion.runMode === 'composer';
}

/** Where a saved reply draft came from: its thread, and what else its suggestion cites. */
export type DraftOrigin = {
  /** The suggestion the draft was written for. */
  suggestion: Pick<Suggestion, 'id' | 'status'>;
  thread: SuggestionTarget;
  /** The suggestion's other items, without the draft's own thread. */
  sources: SuggestionTarget[];
};

/**
 * The origin of the draft `draftId` when a session wrote it for one of the
 * feed's suggestions, open or done; undefined for any other draft.
 */
export function draftOrigin(
  feed: SuggestionFeed,
  draftId: string
): DraftOrigin | undefined {
  for (const suggestion of feed.suggestions) {
    if (suggestion.kind !== 'entity') continue;

    const draft = suggestion.draft;
    if (draft?.partId !== draftId) continue;

    return {
      suggestion: { id: suggestion.id, status: suggestion.status },
      thread: { entityType: draft.entityType, entityId: draft.entityId },
      sources: suggestion.about.filter(
        (target) =>
          target.entityType !== draft.entityType ||
          target.entityId !== draft.entityId
      ),
    };
  }

  return undefined;
}

/**
 * `feed` with the draft `draftId` gone from the cards that link it, as the
 * server answers once the draft is deleted or sent.
 */
export function withoutDraft(
  feed: SuggestionFeed,
  draftId: string
): SuggestionFeed {
  return {
    ...feed,
    suggestions: feed.suggestions.map((suggestion) => {
      if (suggestion.kind !== 'entity' || suggestion.draft?.partId !== draftId)
        return suggestion;
      const { draft: _gone, ...rest } = suggestion;
      return rest;
    }),
  };
}

/** A draft change Mail publishes, as For you reads it. */
export type MailDraftChange = {
  draftId: string;
  deleted?: boolean;
  queued?: boolean;
  sent?: boolean;
  restoration?: { originalDraftId: string };
};

export type DraftChangeEffect =
  | { kind: 'none' }
  | { kind: 'read' }
  | {
      kind: 'drop';
      feed: SuggestionFeed;
      read: 'now' | 'not-yet' | 'until-answered';
      suggestionId: string;
    };

/**
 * What a draft change in Mail does to For you. A deleted or sent draft leaves
 * the card that links it at once, and the feed is read once the server has
 * the change: not for a delete still queued behind an earlier write, which the
 * read would find, and after a send until the server closes its suggestion.
 * Scheduling and unscheduling leave a draft unsent, so they change nothing.
 */
export function draftChangeEffect(
  feed: SuggestionFeed,
  change: MailDraftChange
): DraftChangeEffect {
  if (change.restoration) {
    const linked =
      draftOrigin(feed, change.restoration.originalDraftId) ??
      draftOrigin(feed, change.draftId);
    return linked ? { kind: 'read' } : { kind: 'none' };
  }
  if (!change.deleted && !change.sent) return { kind: 'none' };
  const origin = draftOrigin(feed, change.draftId);
  if (!origin) return { kind: 'none' };
  return {
    kind: 'drop',
    feed: withoutDraft(feed, change.draftId),
    read: change.sent ? 'until-answered' : change.queued ? 'not-yet' : 'now',
    suggestionId: origin.suggestion.id,
  };
}

/** How long someone has waited, in whole hours or days; nothing under an hour. */
export function waitingFor(
  since: string,
  now: Date
): { unit: 'hours' | 'days'; count: number } | undefined {
  const hours = Math.floor((now.getTime() - Date.parse(since)) / 3_600_000);
  if (!(hours >= 1)) return undefined;
  if (hours < 24) return { unit: 'hours', count: hours };

  return { unit: 'days', count: Math.floor(hours / 24) };
}
