import type {
  RoutineCheck,
  RoutineSuggestionCard,
  SuggestOutcome,
  Surface,
} from '../../../generated/scheduled-action/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import type { MacroEntityType } from '../entity';
import {
  appsBody,
  Routine,
  type RoutineApp,
  type RoutineOptions,
  type RoutineTriggerOptions,
  routineBody,
  triggerBody,
} from './routine';
import { RoutineSuggestion } from './suggestion';

/** How {@link RoutineNamespace.spawn} spawns a sub-routine. */
export interface SpawnOptions {
  /** A value for each of the sub-routine's inputs, by name; one with a default may be left out. */
  inputs?: Record<string, unknown>;
  /** When a `once` sub-routine runs (ISO 8601); without it, its `after_minutes` from now, or now. */
  at?: string | Date;
  /** Names it among the routine's sub-routines: spawning with the same key again updates that one. */
  key?: string;
  /** A name instead of the definition's. */
  name?: string;
  /** A trigger to run on instead of the definition's. */
  trigger?: RoutineTriggerOptions;
  /** Whether it starts on; on unless false. */
  enabled?: boolean;
}

const SPAWN_OPTIONS: Record<keyof SpawnOptions, true> = {
  inputs: true,
  at: true,
  key: true,
  name: true,
  trigger: true,
  enabled: true,
};

/** Something created for a routine to use: any handle with an entity type, such as a `Database`. */
export interface CreatedEntity {
  readonly id: string;
  readonly entityType: MacroEntityType;
}

/**
 * Scheduled and event-triggered routines.
 *
 * @routing Use when the agent should do something later, on a schedule or whenever an event occurs: reminders, pings at a later time, recurring reports, checking back on something; not a task with a due date or a meeting.
 *
 * @agent
 * ## Routines
 *
 * - "Remind me", "every Monday", "tomorrow at 9" and "whenever something happens" ask for a routine: work that runs later, as the user, after this conversation ends. A meeting with other people is a calendar event, not a routine.
 * - "Ping me" or "remind me" about an item (a document, task, channel, email thread…) at a later time is a routine with a `once` trigger (a `cron` one when it repeats) and one code step that calls `macro.notifications.send({ body, link })` with the item, held in an `entity` knob, as `link`: a notification on the item, not an Ask AI step that messages them. A ping wanted now is no routine: call `macro.notifications.send` directly.
 * - A routine's run never sees this conversation. Write its instructions to stand alone: what to do, the items involved by id or link, absolute dates, and where to report the result.
 * - Before creating one, look for a routine of the user's that already does this, and update it instead of adding a second.
 * - When a routine's runs start other routines (a follow-up per thread it handles, a check tomorrow on what it did today), define each kind once in the routine's `subRoutines` (name, trigger, `inputs` that change per spawn, steps and knobs) and spawn it from a code step with `subRoutines.<id>.spawn({ inputs, at, key })`. Never write the child's steps into a `macro.routines.create` call inside code: its owner can't read or edit them there, and nothing checks them. The one exception: when saving or checking a routine that doesn't define sub-routines yet reports that they aren't enabled for its owner, create the child inline that way instead.
 * - A routine created by a routine's run, from its code or its Ask AI step, is that routine's sub-routine: it is listed under it, pauses and is deleted with it, and `list()` leaves it out unless asked. A routine has at most 50 active sub-routines (one-time ones that have run don't count); creating another is refused. When a run may create the same routine again, pass a `key` so the second create updates the first instead of adding a duplicate.
 *
 * ### Writing one
 *
 * - Find each named item (channel, person, folder, project, label, tag, agent, database or document) with SDK search. Page and refine for an exact name, ignoring case and a leading # or @. Match "bug-reports" to bug-reports, never bug-reports-archive. Ask the user if zero or several items match exactly.
 * - In code, a trigger watches items through its event filter's `entities`, as references holding the handles the SDK returned, such as `{ type: 'channel', entity: channel }`: never an id, and never an `ids` key.
 * - A code step uses each item it names (the channel it posts in, a person, a task, an email thread, a folder, a database) through an `entity` knob holding the same kind of reference, `{ type: 'entity', name: 'bugsChannel', label: 'Channel to post in', entity_types: ['channel'], value: { type: 'channel', entity: channel } }`, and its code reads it as that handle (`await knobs.bugsChannel.send(text)`), so the user can pick another item later: never a text knob with its name, and never an id in the code. Its `entity_types` lists the fewest kinds the request allows, usually one; a task is `{ type: 'task', entity: task }`.
 * - Create beforehand only what the routine needs to exist before it runs: when the request asks for something new that the routine then uses (a database it adds rows to, a folder it files into, a channel it posts in), create it with the name given and put its handle in the step's entity knob. Create nothing else.
 * - Never do the routine's own work while setting it up; it does its work each time it runs. "Every Monday make a task" makes no task today; "when an email arrives, reply" sends nothing; "post the weekly summary" posts nothing.
 * - In a cron `schedule` (six fields: second minute hour day-of-month month day-of-week), name weekdays MON to SUN: weekday numbers start at 1 = Sunday, so Monday to Friday is `MON-FRI`, never `1-5`.
 * - In code, check the whole routine with `macro.routines.check` before creating it, naming in `created` what you created for it, and fix what it reports until `ok` is true.
 * - Only an Ask AI step reaches apps outside Macro (Linear, GitHub, Notion…); a code step never does. List in `apps` each one the step uses: a connected app from `macro.connectedApps.list(execution)` (`kind` `app`) as `{ slug: app.key, name: app.name }`. Saving refuses an app the user hasn't connected: tell them to connect it.
 *
 * Events an `events` trigger starts on (`EventName` lists every one). People's,
 * agents', bots' and other routines' changes all start routines, except that a
 * routine's own changes never start it again and an agent working for you never
 * starts your routines; agents', bots' and routines' changes start one routine
 * at most 20 times an hour. An agent's channel reply counts once it is finished.
 *
 * - `channel.created`: a channel you can access is created.
 * - `channel.message_posted`: someone sends a message in a selected channel.
 * - `channel.mentioned`: you are @ mentioned in a selected channel.
 * - `document.created`: a document you can access is created. Tasks have their own trigger.
 * - `document.deleted`: a selected document is deleted.
 * - `task.created`: a task you can access is created.
 * - `task.status_changed`: a task's status changes.
 * - `task.priority_changed`: a task's priority changes.
 * - `task.property_changed`: any property on a task changes, such as its assignees, due date, project or effort, including status and priority.
 * - `task.due`: a task you can access comes due: at its due time, or at 9:00 on its due day in its owner's time zone when it has no time. Whoever set the date, it fires once, and not for a task completed, canceled or in the Trash by then. Usually limited to selected tasks.
 * - `task.starting`: a task's start date arrives, the same way. Not its status: a task moving to In Progress is `task.status_changed`.
 * - `email.message_received`: new mail arrives in any of your inboxes, yours or one
 *   delegated to you. Excludes spam, trash, drafts and historical imports.
 * - `email.labeled`: a thread in one of those inboxes gains a Gmail label or
 *   Outlook category someone made, as mail arrives with it or later. Put the
 *   labels from `macro.email.labels()` in the filter's `labels`, alone in its
 *   filter, or leave them out for any label.
 * - `call.started`: a call you start begins. The routine gets the call and who has joined so far.
 * - `call.ended`: a call you joined ends. The routine gets the call's participants and transcript.
 */
export class RoutineNamespace {
  constructor(private readonly client: MacroClient) {}

  /** Construct a lazy routine handle. */
  byId(id: string): Routine {
    return Routine.byId(this.client, id);
  }

  /**
   * Create a routine from `steps`: code steps and at most one Ask AI
   * (`agent`) step. The older single agent task (`prompt`, with `model`,
   * `agent`, or both) still saves and runs as one Ask AI step; write new
   * routines as steps. Set `dangerouslyOperateAsUser` only when the user
   * explicitly asked for it to act, send or post as them. To check on
   * something later, such as a spawned session or a long job, create a
   * routine instead of waiting in a program. A cron `schedule` has 6 fields
   * (second minute hour day-of-month month day-of-week) or 7 with a year; a
   * 7-field schedule that names one date runs once. A code step's `source`
   * exports `async function main({ macro, run, trigger, steps, knobs })` and
   * is type-checked against this SDK when saved. A rejected routine throws a
   * `MacroApiError` whose message says what the server refused, including
   * type-check errors.
   *
   * Inside a routine's run, the new routine is that routine's sub-routine
   * ({@link Routine.parent}). Pass `key` there to name it: creating with the
   * same key again updates that sub-routine instead of adding another, so a
   * run that repeats is safe. Without a key every create adds a routine, and
   * the 51st active sub-routine is refused. Outside a routine's run a key is
   * rejected.
   *
   * @example
   * // Every ten minutes, in New York time.
   * const routine = await macro.routines.create({
   *   name: 'Check the import',
   *   trigger: {
   *     type: 'cron',
   *     schedule: '0 0/10 * * * *',
   *     timezone: 'America/New_York',
   *   },
   *   steps: [
   *     {
   *       type: 'agent',
   *       instructions: 'Read the import task and post its status in the channel.',
   *       model: 'anthropic/claude-sonnet-5-5',
   *     },
   *   ],
   * });
   * // Once, at 14:30 on 3 November 2027.
   * await macro.routines.create({
   *   name: 'Follow up on the review',
   *   trigger: { type: 'cron', schedule: '0 30 14 3 11 * 2027', timezone: 'UTC' },
   *   steps: [
   *     {
   *       type: 'agent',
   *       instructions: 'Read the review session and summarize its outcome.',
   *       model: 'anthropic/claude-sonnet-5-5',
   *     },
   *   ],
   * });
   * // A code step that posts in a channel the user can swap later, disabled
   * // until turned on. The user asked for the post to come from them.
   * // `channel` is the channel the user named, found with `macro.channels.search`.
   * await macro.routines.create({
   *   name: 'Say hello',
   *   trigger: { type: 'once', at: '2027-11-03T14:30:00Z' },
   *   enabled: false,
   *   steps: [
   *     {
   *       type: 'code',
   *       title: 'Post hello',
   *       source: `export async function main({ knobs }: StepContext) {
   *   await knobs.channel.send('Hello');
   * }`,
   *       knobs: [
   *         {
   *           type: 'entity',
   *           name: 'channel',
   *           label: 'Channel to post in',
   *           entity_types: ['channel'],
   *           value: { type: 'channel', entity: channel },
   *         },
   *       ],
   *       sentence: 'Post hello in {channel}.',
   *     },
   *   ],
   *   dangerouslyOperateAsUser: true,
   * });
   * // In a routine's code step: one follow-up per task, however often it runs.
   * await macro.routines.create(
   *   {
   *     name: `Check on ${taskName}`,
   *     trigger: { type: 'once', at: tomorrow },
   *     steps: [
   *       {
   *         type: 'agent',
   *         instructions: `Read task ${taskId} and post its status in the channel.`,
   *         model: 'anthropic/claude-sonnet-5-5',
   *       },
   *     ],
   *   },
   *   { key: `check-${taskId}` },
   * );
   *
   * @write
   */
  async create(
    options: RoutineOptions,
    extra?: {
      /**
       * Names the routine among its parent's sub-routines, up to 200
       * characters. Only inside a routine's run.
       */
      key?: string;
    },
  ): Promise<Routine> {
    return Routine.from(
      this.client,
      unwrap(
        await this.client.scheduledAction.createScheduledAction({
          body: { ...routineBody(options), enabled: options.enabled ?? true },
          query: { key: extra?.key },
        }),
      ),
    );
  }

  /**
   * Spawn one of the running routine's sub-routines, by the id its
   * `subRoutines` gives it: only inside a routine's run. A code step reads
   * this as `subRoutines.<id>.spawn(options)`, typed from the definition;
   * a sub-routine's own steps spawn siblings with it. The new routine runs
   * the definition's steps with `inputs`, on its trigger (a `once` one at
   * `at`) unless `trigger` replaces it, and is the routine's sub-routine:
   * capped, paused and deleted with it. Pass `key` so a run that repeats
   * updates the one it spawned before instead of adding another. Throws a
   * `MacroApiError` naming an unknown sub-routine or an input that doesn't fit.
   *
   * @example
   * // In a code step of a routine that defines `check_replies`.
   * await macro.routines.spawn('check_replies', {
   *   inputs: { threadId: thread.id },
   *   at: tomorrow,
   *   key: thread.id,
   * });
   *
   * @write
   */
  async spawn(
    subRoutine: string,
    options: SpawnOptions = {},
  ): Promise<Routine> {
    rejectUnknownOptions('routines.spawn', options, SPAWN_OPTIONS);
    const at =
      options.at instanceof Date ? options.at.toISOString() : options.at;
    return Routine.from(
      this.client,
      unwrap(
        await this.client.scheduledAction.spawnSubRoutine({
          body: {
            subRoutine,
            inputs: options.inputs,
            at,
            key: options.key,
            name: options.name,
            trigger: options.trigger ? triggerBody(options.trigger) : undefined,
            enabled: options.enabled,
          },
        }),
      ),
    );
  }

  /**
   * Check a routine without saving it: the checks `create` makes, including
   * type-checking its code steps, with nothing saved. Returns whether it
   * would save (`ok`), what would stop it (`problems`), the code steps that
   * don't type-check (`steps`, by place among the steps) and the routine as
   * it would be stored. Check before creating, and fix what it reports.
   * `created` names what you created for the routine to use, such as the
   * database it writes to, so whoever reviews a drafted routine knows it
   * exists. `missingApps` names apps the routine's Ask AI step needs that
   * the user hasn't connected (a connector's `slug` and `name` from
   * `macro.connectedApps.discover`), which a drafted routine's review asks
   * them to connect; the check returns them as `missingApps`.
   *
   * @example
   * const check = await macro.routines.check({
   *   name: 'Say hello',
   *   trigger: { type: 'once', at: '2027-11-03T14:30:00Z' },
   *   steps: [{ type: 'code', title: 'Post hello', source }],
   * });
   * if (!check.ok) return { problems: check.problems, steps: check.steps };
   *
   * @readonly
   */
  async check(
    options: RoutineOptions,
    extra?: {
      created?: CreatedEntity[];
      missingApps?: readonly RoutineApp[];
    },
  ): Promise<RoutineCheck> {
    const missingApps = appsBody(extra?.missingApps);
    return unwrap(
      await this.client.scheduledAction.checkScheduledAction({
        body: {
          routine: {
            ...routineBody(options),
            enabled: options.enabled ?? true,
          },
          created: (extra?.created ?? []).map((item) => ({
            entityType: item.entityType,
            entityId: item.id,
          })),
          // Sent only when named, so a check reaches a server without it.
          ...(missingApps?.length ? { missingApps } : {}),
        },
      }),
    );
  }

  /**
   * Suggest a routine to the user. Only a routines generation session may
   * call this; any other session gets a 403. Suggest a catalog routine by
   * `key` with `knobs`, or a `routine` the catalog lacks, written as `check`
   * takes it and checked the same way. `surfaces` are the parts of the app
   * whose sidebar shows it, best fit first; `reason` is one line, shown to
   * the user, naming no one's email address; `keepProbability` is the
   * chance, from 0 to 1, that the user keeps it on. A drafted `routine`
   * also shows in the user's Suggestions feed, as its `card` says; a catalog
   * routine takes no `card`. Returns whether it was kept (`ok`) and, when
   * not, the `problems` to fix before suggesting it again.
   *
   * @example
   * const outcome = await macro.routines.suggest({
   *   kind: 'catalog',
   *   key: 'inbox',
   *   knobs: {},
   *   reason: 'Most of your mail is supplier updates',
   *   surfaces: ['email'],
   *   keepProbability: 0.6,
   * });
   * if (!outcome.ok) return outcome.problems;
   *
   * @write
   */
  async suggest(
    suggestion:
      | {
          kind: 'catalog';
          key: string;
          knobs?: Record<string, unknown>;
          reason: string;
          surfaces: Surface[];
          keepProbability: number;
        }
      | {
          kind: 'routine';
          routine: RoutineOptions;
          created?: CreatedEntity[];
          reason: string;
          surfaces: Surface[];
          keepProbability: number;
          /** How it shows in the user's Suggestions feed: a short title, an importance from 0 to 100, and fitting categories. */
          card: RoutineSuggestionCard;
        },
  ): Promise<SuggestOutcome> {
    const body =
      suggestion.kind === 'catalog'
        ? { ...suggestion, knobs: suggestion.knobs ?? {} }
        : {
            kind: suggestion.kind,
            routine: {
              ...routineBody(suggestion.routine),
              enabled: false,
            },
            created: (suggestion.created ?? []).map((item) => ({
              entityType: item.entityType,
              entityId: item.id,
            })),
            reason: suggestion.reason,
            surfaces: suggestion.surfaces,
            keepProbability: suggestion.keepProbability,
            card: suggestion.card,
          };
    return unwrap(await this.client.scheduledAction.suggestRoutine({ body }));
  }

  /**
   * Every routine suggestion AI made for the user, open or not, and how
   * many more this session may hand back. Only a routines generation
   * session may call this. Retire with `suggestion.retire(reason)` what no
   * longer fits; suggestions are never rewritten.
   *
   * @mcp-exclude only a routines generation session may call it
   * @readonly
   */
  async review(): Promise<{
    suggestions: RoutineSuggestion[];
    keptLeft: number;
  }> {
    const review = unwrap(
      await this.client.scheduledAction.reviewRoutineSuggestions(),
    );
    return {
      suggestions: review.suggestions.map((record) =>
        RoutineSuggestion.from(this.client, record),
      ),
      keptLeft: review.keptLeft,
    };
  }

  /**
   * List the user's top-level routines, as their Routines list shows them:
   * sub-routines, which other routines' runs created, are left out. Pass
   * `parent` for one routine's sub-routines (its newest finished one-time
   * ones included), or `includeChildren` to add active sub-routines; each
   * sub-routine names its {@link Routine.parent} and
   * {@link Routine.createdByRun}. `includeEvents` adds event-triggered
   * routines.
   *
   * @readonly
   */
  async list(options?: {
    includeEvents?: boolean;
    includeChildren?: boolean;
    parent?: Routine;
  }): Promise<Routine[]> {
    return unwrap(
      await this.client.scheduledAction.listScheduledActions({
        query: {
          include_events: options?.includeEvents,
          include_children: options?.includeChildren,
          parent: options?.parent?.id,
        },
      }),
    ).map((record) => Routine.from(this.client, record));
  }
}
