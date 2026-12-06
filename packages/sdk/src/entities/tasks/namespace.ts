import type { MacroClient } from '../../utils/client';
import type { Agent } from '../agents/agent';
import type { Initiative } from '../initiatives/initiative';
import type { Project } from '../projects/project';
import type { SearchOpts } from '../search/options';
import type { Team } from '../teams/team';
import type { User } from '../users/user';
import { type SimilarTask, Task, type TaskSummary } from './task';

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
 * Assignees are people only; an agent goes in the task's single Agent field
 * (`agent` on create, `task.setAgent`), and setting it starts that agent
 * working by itself on the setter's AI allowance, so set one only when asked.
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
 */
export class TaskNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to a task by document id. Details load on first access. */
  byId(id: string): Task {
    return Task.byId(this.client, id);
  }

  /**
   * Create a task, with its initiative, assignees, agent, start and due
   * dates in the same request. The task starts Not started.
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
     * People assigned; defaults to the person the caller acts for (an agent
     * creating a task assigns its person, never itself). Pass `[]` to leave
     * it unassigned. Agents go in `agent`, never here.
     */
    assignees?: User[];
    /**
     * The agent that works on the task: it starts by itself as soon as the
     * task exists, using the AI allowance of whoever set it. Set it only when
     * the user asks for an agent to work on the task. Left out, the task gets
     * none of its own (it takes its initiative's agent, if that has one).
     */
    agent?: Agent;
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
    /** Scopes the team task number; may be omitted when the creator belongs to exactly one team. */
    team?: Team;
    /** Defaults to team sharing, or private when the session cannot share. */
    shareWithTeam?: boolean;
  }): Promise<Task> {
    return Task.create(this.client, opts);
  }

  /**
   * Names and state of many tasks in one request, in the order given. Tasks
   * that no longer exist are left out.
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
