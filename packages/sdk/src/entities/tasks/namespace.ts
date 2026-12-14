import { v7 as uuidv7 } from 'uuid';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Company } from '../crm/company';
import type { Contact } from '../crm/contact';
import type { Initiative } from '../initiatives/initiative';
import type { Project } from '../projects/project';
import { PropertyOption } from '../properties/property-option';
import type { SearchOpts } from '../search/options';
import type { Team } from '../teams/team';
import type { User } from '../users/user';
import { type SimilarTask, Task, type TaskSummary } from './task';

/** The Status property's definition id. */
const STATUS_PROPERTY_ID = '00000001-0000-0000-0000-000000000002';

/** The category a Status belongs to; it decides when a task counts as done. */
export type TaskStatusCategory =
  | 'backlog'
  | 'unstarted'
  | 'started'
  | 'completed'
  | 'canceled';

/**
 * Tasks: one `create` call sets initiative, assignees and due date; one
 * `summaries` call reads many names (`name()` loads each whole document).
 * Creating a task needs only what the request states; don't research what it
 * describes unless asked.
 *
 * @routing Use when creating, assigning or updating tasks, logging or planning time on a task (blocking or setting aside time for one) or running a timer, reporting on open or overdue tasks, or managing reusable task templates; not reminders, which are routines.
 *
 * @agent
 * Never edit, merge or delete the tasks `findSimilar` matches unless the user asks.
 * Link a task to a CRM company or contact with `create`'s `customer`, or
 * `task.setCustomer` on an existing task: they set its built-in Companies and
 * Contacts, and a contact also sets its company. Never create a property for
 * it, and never stand in for it with an @mention.
 * When changing both of a task's dates, set the Due Date before the Start Date:
 * a start after the current due date is saved as that due date.
 * Give a day without a time as a `'YYYY-MM-DD'` string (`dueDate: '2026-12-05'`);
 * a whole-day date value is that date at 00:00 UTC (`2026-12-05T00:00:00Z`).
 * A time of day a person gives for a task's dates is in their time zone (the
 * one your context's current time names) unless they name another: write it
 * with that zone's UTC offset on that date, which daylight saving time can
 * change, and mark it as timed (`withTimes`, or `has_time: true` on a date
 * value). When the context says the time zone is unknown, it is UTC: say which
 * zone you used.
 * A task or project holds at most one agent among its assignees, and only an
 * agent the person you act for can use (theirs, their team's or a built-in
 * one): a second agent, or someone else's, is refused. Assigning an agent
 * starts it working on the task straight away, on that person's AI allowance;
 * removing or replacing it never stops a session already running. Assign an
 * agent only when asked. A project's agent is given to each task created in
 * or moved into the project that has no agent of its own; tasks already in it
 * are left as they are.
 */
export class TaskNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to a task by document id. Details load on first access. */
  byId(id: string): Task {
    return Task.byId(this.client, id);
  }

  /**
   * Create a task, with its initiative, assignees, start and due dates and
   * CRM customer in the same request. The task starts Not started.
   *
   * @write
   */
  create(opts: {
    name: string;
    markdown?: string;
    /** Folder the task document is filed in; unrelated to `initiative`. */
    project?: Project;
    /** The initiative (shown as the task's Project in the app) it belongs to. */
    initiative?: Initiative;
    /**
     * Assignees, people and at most one agent; defaults to the creator (for
     * an agent, the person it acts for, never the agent). Pass `[]` to leave
     * it unassigned.
     */
    assignees?: User[];
    /**
     * The day the task is due, kept as a whole day: a `'YYYY-MM-DD'` day
     * (`'2026-12-05'`), sent as that date at 00:00 UTC, or a Date, sent as
     * its instant (so `new Date('2026-12-05')` for that whole day).
     */
    dueDate?: Date | string;
    /**
     * The day work on the task starts, kept as a whole day, given like
     * `dueDate`. A start after `dueDate` is saved as the due date.
     */
    startDate?: Date | string;
    /**
     * Keeps the time of day of `startDate` and `dueDate`, making each an
     * exact moment (a 2 to 4 PM block) instead of a whole day. A time the
     * person gives is in their time zone (the one your context's current time
     * names) unless they name another: build the Date from a timestamp with
     * that zone's UTC offset on that date, which daylight saving time can make
     * different from today's (3 PM on a winter day in New York is
     * `new Date('2026-11-30T15:00:00-05:00')`). When the context says the time
     * zone is unknown, it is UTC: say which zone you used.
     */
    withTimes?: boolean;
    /**
     * The CRM company or contact the task is for, listed on that record's
     * Tasks tab; a contact also sets its company. Link a task to a CRM
     * record this way, never through a property you create.
     */
    customer?: Company | Contact;
    /** Scopes the team task number; may be omitted when the creator belongs to exactly one team. */
    team?: Team;
    /** Defaults to team sharing, or private when the session cannot share. */
    shareWithTeam?: boolean;
  }): Promise<Task> {
    return Task.create(this.client, opts);
  }

  /**
   * Add a status to your own task statuses, or your team's when you are a
   * team owner or admin. It goes last in its category, which never changes.
   * Read a catalog's statuses with the Status property's `options()`.
   * Needs custom task statuses enabled for your team; without them it fails
   * with 403 "custom task statuses are not enabled for this team".
   *
   * @write
   */
  async createStatus(opts: {
    name: string;
    category: TaskStatusCategory;
    /** `#RRGGBB`; omitted to use the category's color. */
    color?: string;
    /** The team whose statuses to add to; omitted for your own. */
    team?: Team;
  }): Promise<PropertyOption> {
    const record = unwrap(
      await this.client.properties.createStatusOption({
        body: {
          id: uuidv7(),
          name: opts.name,
          group: opts.category,
          color: opts.color,
          team_id: opts.team?.id,
        },
      }),
    );
    return PropertyOption.from(this.client, STATUS_PROPERTY_ID, record);
  }

  /**
   * Rename or recolor a status. A `null` color puts back the category's. A
   * built-in status edits your own catalog's copy of it, or your team's with
   * `team`, copying every built-in into that catalog on its first such edit.
   * Needs custom task statuses enabled for your team; without them it fails
   * with 403 "custom task statuses are not enabled for this team".
   *
   * @write
   * @idempotent
   * @mcp-exclude Takes a handle built from a listing record, which an MCP call can't reference.
   */
  async updateStatus(
    status: PropertyOption,
    updates: { name?: string; color?: string | null },
    opts?: { team?: Team },
  ): Promise<PropertyOption> {
    const record = unwrap(
      await this.client.properties.updateStatusOption({
        path: { option_id: status.id },
        body: {
          team_id: opts?.team?.id,
          name: updates.name,
          color: updates.color === null ? '' : updates.color,
        },
      }),
    );
    return PropertyOption.from(this.client, STATUS_PROPERTY_ID, record);
  }

  /**
   * Set the order of every active status in your own catalog, or your
   * team's. Pass them all; a status keeps its category, and a built-in
   * stands for the catalog's copy of it.
   * Needs custom task statuses enabled for your team; without them it fails
   * with 403 "custom task statuses are not enabled for this team".
   *
   * @write
   * @idempotent
   * @mcp-exclude Takes handles built from a listing record, which an MCP call can't reference.
   */
  async reorderStatuses(
    statuses: PropertyOption[],
    opts?: { team?: Team },
  ): Promise<void> {
    unwrap(
      await this.client.properties.reorderStatusOptions({
        body: {
          option_ids: statuses.map((status) => status.id),
          team_id: opts?.team?.id,
        },
      }),
    );
  }

  /**
   * Archive a status: tasks that have it keep it, and it is no longer
   * offered. A catalog keeps at least one unstarted and one completed status.
   * A built-in status archives your own catalog's copy, or your team's with
   * `team`.
   * Needs custom task statuses enabled for your team; without them it fails
   * with 403 "custom task statuses are not enabled for this team".
   *
   * @destructive
   * @idempotent
   * @mcp-exclude Takes a handle built from a listing record, which an MCP call can't reference.
   */
  async archiveStatus(
    status: PropertyOption,
    opts?: { team?: Team },
  ): Promise<void> {
    unwrap(
      await this.client.properties.archiveStatusOption({
        path: { option_id: status.id },
        query: { team_id: opts?.team?.id },
      }),
    );
  }

  /**
   * Names and state of many tasks, one request per 100 tasks, in the order
   * given. Tasks that no longer exist or that the caller may not read are left
   * out.
   *
   * @readonly
   */
  summaries(tasks: Task[]): Promise<TaskSummary[]> {
    return Task.summaries(this.client, tasks);
  }

  /**
   * Existing tasks like a task with this `title` and `body` (not `create`'s
   * `name` and `markdown`), yours or your team's, most similar first. Call it
   * in the same program as `create`: create only when nothing is a likely
   * duplicate, and otherwise return the matches and ask the user instead of
   * creating.
   *
   * @readonly
   */
  findSimilar(opts: { title: string; body?: string }): Promise<SimilarTask[]> {
    return Task.findSimilar(this.client, opts);
  }

  /**
   * The tasks the GitHub pull request at `url` references, oldest link first.
   *
   * @readonly
   */
  forPullRequest(url: string): Promise<Task[]> {
    return Task.forPullRequest(this.client, url);
  }

  /**
   * Search tasks by name and content, most relevant first, auto-paginated; `maxItems` caps the total.
   *
   * @readonly
   */
  search(query: string, opts?: SearchOpts): AsyncGenerator<Task> {
    return Task.search(this.client, query, opts);
  }
}
