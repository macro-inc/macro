import type {
  Category,
  EntityAction,
  EntityAppearance,
  RunMode,
  Target,
} from '../../../generated/scheduled-action/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import {
  outcome,
  Suggestion,
  type SuggestionItem,
  type SuggestionWriteOutcome,
  target,
  targets,
} from './suggestion';

/** What a suggestions session reads before managing the user's suggestions. */
export interface SuggestionsReview {
  /** Open suggestions first, best first, then closed ones newest first. */
  readonly suggestions: Suggestion[];
  /** The topics those suggestions belong to, in the order they first appear. */
  readonly topics: SuggestionTopic[];
  /** Open suggestions the user has, and the most they may have. */
  readonly open: number;
  readonly openLimit: number;
  /** Suggestions this session's generation may still add or bring back. */
  readonly newLeft: number;
}

/** One result in the user's work that the suggestions grouped under it all end at, such as a renewal or an event. */
export interface SuggestionTopic {
  /** Names the topic across nights. */
  readonly key: string;
  readonly name: string;
  /** Why it matters now; undefined without a reason, once one of its suggestions was done since it was written, or while the user can't open its source. */
  readonly reason: SuggestionTopicReason | undefined;
  /** How many open suggestions belong to it. */
  readonly open: number;
}

/** Why a topic matters now: one fact, and the item that states it. */
export interface SuggestionTopicReason {
  readonly text: string;
  readonly source: Target;
}

/** A topic to name, or to name again: its key's name and reason are replaced. */
export interface SuggestionTopicInput {
  /** A short lowercase key, the same every night for the same topic, such as `area:security`. */
  key: string;
  /** What it is, in one to four words. Names no one's email address, phone number or street address. */
  name: string;
  /** Why it matters now. For You doesn't show it, so sessions leave it out; earlier callers may still send it. */
  reason?: SuggestionTopicReasonInput;
}

/** Why a topic matters now, as `nameTopic` takes it. */
export interface SuggestionTopicReasonInput {
  /** One fact, in one line. Names no one's email address, phone number or street address. */
  text: string;
  /** The item that states it, with the message as its `part` in a channel or an email thread; the user sees the reason only while they can open it. */
  source: SuggestionItem;
}

/** How much of the user's feed to read, and for which time zone. */
export interface SuggestionListOptions {
  /** Most open suggestions to return, best first; all when unset. At least 1. With a limit, the done ones are left out. */
  limit?: number;
  /**
   * The user's IANA time zone, such as `Europe/Paris`, when known (say, their
   * calendar's): reading the feed with it schedules their nightly suggestions
   * in their night. Never pass the zone the program happens to run in.
   */
  timezone?: string;
}

/** Fields every new suggestion has. */
interface SuggestionBase {
  /** A short lowercase key, the same every night for the same suggestion, such as `thread:<id>:reply`. */
  dedupKey: string;
  /** What to do, in a few words. Names no one's email address, phone number or street address. */
  title: string;
  /** Why, in a line or two, likewise. */
  summary: string;
  /** 0 to 100. */
  importance: number;
  categories?: Category[];
  /** The key of the topic it belongs to, named with `nameTopic` first, or `null` for none; left out, a suggestion that exists keeps its own. */
  topic?: string | null;
  /** The icon and colour its card shows: a Macro icon, `{ kind: 'macro', name }`, and a palette colour. Left out, a suggestion that exists keeps its own. */
  appearance?: EntityAppearance;
  /** The items it is about, as handles the SDK returned. */
  about?: SuggestionItem[];
  /** Why, for the change log; required to bring back a suggestion the user dismissed. */
  reason?: string;
}

/** A new suggestion, or a new version of the one with the same `dedupKey`. */
export type SuggestionInput =
  | (SuggestionBase & {
      kind: 'prompt';
      /** What an agent is asked to do, as the user would ask it. */
      prompt: string;
      /** `composer`: opened prefilled for the user to send. `background`: run in a hidden session, the user sees the result. */
      runMode: RunMode;
      /** Only for `background`: what the run posts or sends, and where, in one plain sentence ("Posts the weekly status summary in #ops"). The card shows it, and running the suggestion approves exactly that; leave it out when the run posts and sends nothing. */
      sends?: string;
    })
  | (SuggestionBase & {
      kind: 'entity';
      /** What to do about the items in `about` (at least one). */
      action: EntityAction;
    });

/**
 * The user's suggestions: proactive suggestions in their feed.
 *
 * @routing Use when the user asks about their Suggestions feed of proactive suggestions or wants to take one up or dismiss one, or when a suggestions generation session manages that feed; not for routines, tasks or reminders the user asks to create.
 *
 * @agent
 * ## Suggestions
 *
 * Each suggestion is a prompt to run, a note about specific items, or a routine suggestion.
 *
 * ### For the user
 *
 * - Read their feed with `macro.suggestions.list()`: their open suggestions, best first, then those done in the last day. Each one's `status` says where it is: `open`, `running` (its background run is under way), `failed` (its last run failed; the user can run it again from the app) or `done`. When they just dismissed one, or marked one done by acting on it, by mistake, `suggestion.restore()` brings it back within five minutes. When they want a running one stopped but kept, call `suggestion.stopRun()`: it is open again once the run stops.
 * - When they take one up, call `suggestion.accept()`. A background prompt suggestion is then only taken on: the user starts its run from the app, so tell them it is ready to run there; never try to run it another way. A reply suggestion is also only taken on: it stays open until the user replies on its item, which makes it done, so help them reply, using its `draft` when it has one. Any other suggestion becomes done, so do it yourself: run a composer prompt suggestion's `prompt`, or do an entity suggestion's `action` on the items in `about`. A routine suggestion can't be accepted (400): the user saves its routine from the app.
 * - When they don't want one, call `suggestion.dismiss()`.
 * - Never suggest, rewrite or retire suggestions for the user: only a suggestions generation session may, and any other session gets a 403.
 *
 * ### In a suggestions generation session
 *
 * - Read every suggestion first with `macro.suggestions.review()`. Then add with `suggest` (naming a topic several suggestions share with `nameTopic` first), change with `suggestion.rewrite`, and retire with `suggestion.retire` what no longer matters. Never `list`, `accept` or `dismiss`: those are the user's, and a generation session gets a 403.
 * - Each write answers `{ ok, problems }`: when `ok` is false, fix what `problems` says and try again.
 * - Name items in `about`, never in words: titles, summaries and prompts name no one's email address, phone number or street address.
 * - A reply suggestion may carry a reply draft: write it with `macro.email.createDraft({thread, replyingTo, ...}, await thread.link())`, never send it, and attach it with `suggestion.attachDraft(draft, reason)`. Write none in a thread that already holds a draft (`thread.drafts()`).
 *
 * ### In a suggestion's background run
 *
 * - Just before your last message, call `macro.suggestions.reportRun(line)` once: one plain line for the user's card saying what you did, then what you sent (`'12 seats added · Nothing was sent'`).
 *
 * @mcp-exclude Suggestions are written by hidden generation sessions and acted on in the app, not over MCP.
 */
export class SuggestionNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * The user's feed: their open suggestions about items they can still open, best
   * first, then those done in the last day, most recently first. Each one's
   * `status` is `open`, `running`, `failed` or `done`. With a `limit`, at
   * most that many open ones and no done ones. For the user's own agent; a
   * generation session gets a 403.
   *
   * @experimental enable-suggestions
   * @readonly
   * @example
   * const suggestions = await macro.suggestions.list({ limit: 5 });
   * return suggestions.map((suggestion) => ({ title: suggestion.title, status: suggestion.status }));
   */
  async list(options: SuggestionListOptions = {}): Promise<Suggestion[]> {
    rejectUnknownOptions('suggestions.list', options, {
      limit: true,
      timezone: true,
    });
    const feed = unwrap(
      await this.client.scheduledAction.listSuggestions({
        query: { timezone: options.timezone, limit: options.limit },
      }),
    );
    return [...feed.suggestions, ...(feed.done ?? [])].map((suggestion) =>
      Suggestion.from(this.client, suggestion),
    );
  }

  /**
   * Every suggestion of the user's, open or not, and how many more may be added. Only a suggestions generation session may.
   *
   * @experimental enable-suggestions
   * @readonly
   */
  async review(): Promise<SuggestionsReview> {
    const review = unwrap(
      await this.client.scheduledAction.reviewSuggestions(),
    );
    return {
      suggestions: review.suggestions.map((suggestion) =>
        Suggestion.from(this.client, suggestion),
      ),
      // A server from before topics sends none.
      topics: (review.topics ?? []).map((topic) => ({
        ...topic,
        reason: topic.reason ?? undefined,
      })),
      open: review.open,
      openLimit: review.openLimit,
      newLeft: review.newLeft,
    };
  }

  /**
   * Add a suggestion, or a new version of the one with the same `dedupKey`: an
   * open one is updated in place, a retired one comes back, and a dismissed
   * one comes back only with a `reason`. Its kind never changes.
   *
   * @experimental enable-suggestions
   * @write
   * @example
   * const outcome = await macro.suggestions.suggest({
   *   kind: 'entity',
   *   dedupKey: `thread:${thread.id}:reply`,
   *   title: 'Reply to the venue',
   *   summary: 'They asked for a headcount by Friday.',
   *   importance: 80,
   *   categories: ['important'],
   *   about: [{ entity: thread }],
   *   action: 'reply',
   * });
   * if (!outcome.ok) return outcome.problems;
   */
  async suggest(suggestion: SuggestionInput): Promise<SuggestionWriteOutcome> {
    const { about, ...rest } = suggestion;
    return outcome(
      this.client,
      unwrap(
        await this.client.scheduledAction.addSuggestion({
          body: { ...rest, about: targets(about ?? []) },
        }),
      ),
    );
  }

  /**
   * Name a topic, an area of the user's work that suggestions are sorted into,
   * or replace the name and reason of the one with the same `key`. Then give suggestions its key as `topic`.
   * Only a suggestions generation session may.
   *
   * @experimental enable-suggestions
   * @write
   * @example
   * const outcome = await macro.suggestions.nameTopic({
   *   key: 'area:security',
   *   name: 'Security',
   * });
   * if (!outcome.ok) return outcome.problems;
   */
  async nameTopic(
    topic: SuggestionTopicInput,
  ): Promise<SuggestionWriteOutcome> {
    rejectUnknownOptions('suggestions.nameTopic', topic, {
      key: true,
      name: true,
      reason: true,
    });
    if (topic.reason) {
      rejectUnknownOptions('suggestions.nameTopic reason', topic.reason, {
        text: true,
        source: true,
      });
      rejectUnknownOptions(
        'suggestions.nameTopic reason source',
        topic.reason.source,
        { entity: true, part: true },
      );
    }
    return outcome(
      this.client,
      unwrap(
        await this.client.scheduledAction.nameSuggestionTopic({
          body: {
            key: topic.key,
            name: topic.name,
            reason: topic.reason && {
              text: topic.reason.text,
              source: target(topic.reason.source),
            },
          },
        }),
      ),
    );
  }

  /**
   * In a suggestion's background run, call this once, just before your last
   * message: one plain line for the user's card saying what you did, then what
   * you sent, such as `'12 seats added · Nothing was sent'`. At most 120
   * characters, naming no one's email address, phone number or street
   * address. A later call replaces it. When `ok` is false, fix what `problems`
   * says and call it again. Any other session gets a 403.
   *
   * @experimental enable-suggestions
   * @write
   * @example
   * const outcome = await macro.suggestions.reportRun('Compared 3 quotes · Nothing was sent');
   * if (!outcome.ok) return outcome.problems;
   */
  async reportRun(report: string): Promise<SuggestionWriteOutcome> {
    return outcome(
      this.client,
      unwrap(
        await this.client.scheduledAction.reportSuggestionRun({
          body: { report },
        }),
      ),
    );
  }
}
