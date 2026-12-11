import type {
  DocumentPreviewData,
  PropertyInput,
  SetPropertyValue,
} from '../../../generated/storage/types.gen';
import { documentCard, type MentionPart, wrapXml } from '../../mentions';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { Company } from '../crm/company';
import { Contact } from '../crm/contact';
import { Document, searchHitDetail } from '../documents/document';
import type { Initiative } from '../initiatives/initiative';
import type { Project } from '../projects/project';
import { PropertyDefinition } from '../properties/property-definition';
import { entitySearch } from '../search/options';
import { Team } from '../teams/team';
import {
  type PlannedSession,
  type PlannedSessionsOptions,
  type PlanTimeOptions,
  plannedSessions,
  planTime,
} from '../time/planned-session';
import {
  type LogTimeOptions,
  logTime,
  type StartTimerOptions,
  startTimer,
  type TimeEntriesOptions,
  type TimerStart,
  timeEntries,
  timeLogged,
} from '../time/task-time';
import type { TimeEntry } from '../time/time-entry';
import { User } from '../users/user';

/** The most ids one document preview request may name; the server refuses more. */
const PREVIEW_BATCH_SIZE = 100;

/**
 * System task property definitions and Status options. Values mirror
 * `SystemPropertyKey` and `StatusOption` in the backend's `system_properties`
 * crate.
 */
const ASSIGNEES_PROPERTY_ID = '00000001-0000-0000-0000-000000000001';
const COMPANIES_PROPERTY_ID = '00000001-0000-0000-0000-00000000000c';
const CONTACTS_PROPERTY_ID = '00000001-0000-0000-0000-000000000013';
const DEPENDS_ON_PROPERTY_ID = '00000001-0000-0000-0000-000000000007';
const BLOCKING_PROPERTY_ID = '00000001-0000-0000-0000-000000000017';
const STATUS_PROPERTY_ID = '00000001-0000-0000-0000-000000000002';
const PRIORITY_PROPERTY_ID = '00000001-0000-0000-0000-000000000003';
const DUE_DATE_PROPERTY_ID = '00000001-0000-0000-0000-000000000004';
const PROJECT_PROPERTY_ID = '00000001-0000-0000-0000-000000000014';
const START_DATE_PROPERTY_ID = '00000001-0000-0000-0000-000000000015';
const NOT_STARTED_STATUS_OPTION_ID = '00000001-0000-0000-0002-000000000001';
const COMPLETED_STATUS_OPTION_ID = '00000001-0000-0000-0002-000000000004';
const STATUS_OPTION_IDS = {
  backlog: '00000001-0000-0000-0002-000000000006',
  not_started: NOT_STARTED_STATUS_OPTION_ID,
  in_progress: '00000001-0000-0000-0002-000000000002',
  in_review: '00000001-0000-0000-0002-000000000003',
  completed: COMPLETED_STATUS_OPTION_ID,
  canceled: '00000001-0000-0000-0002-000000000005',
  duplicate: '00000001-0000-0000-0002-000000000007',
} as const;

const TASK_PRIORITIES = ['low', 'medium', 'high', 'urgent'] as const;
const PRIORITY_OPTION_IDS: Readonly<Record<TaskPriority, string>> = {
  low: '00000001-0000-0000-0003-000000000001',
  medium: '00000001-0000-0000-0003-000000000002',
  high: '00000001-0000-0000-0003-000000000003',
  urgent: '00000001-0000-0000-0003-000000000004',
};

/** A task's Priority, as `Task.setPriority` takes it and `Task.priority` gives it. */
export type TaskPriority = (typeof TASK_PRIORITIES)[number];

/** A task's Status, as `Task.setStatus` takes it. */
export type TaskStatus = keyof typeof STATUS_OPTION_IDS;

/** A task's name and state from one batched read, without its content. */
export interface TaskSummary {
  task: Task;
  name: string;
  owner: User;
  updatedAt?: string;
  completed: boolean;
}

/** The `owner/repo/pull/number` key of a GitHub pull request URL. */
function pullRequestKey(url: string): string {
  const match = url.match(
    /^https:\/\/github\.com\/([^/]+)\/([^/]+)\/pull\/([1-9][0-9]*)\/?(?:[?#].*)?$/i,
  );
  if (!match) {
    throw new Error(
      `Expected a GitHub pull request URL like https://github.com/owner/repo/pull/1, got ${url}`,
    );
  }
  return `${match[1]}/${match[2]}/pull/${match[3]}`;
}

/** An existing task that looks like the same work as a proposed one. */
export interface SimilarTask {
  /** The existing task. */
  task: Task;
  /** The existing task's name. */
  name: string;
  /** Cosine similarity of the two tasks' embeddings, from 0 to 1. */
  similarity: number;
}

/**
 * A Macro task: a document with sub-type `task`, so every `Document` method
 * works on it, including `content` and `edit` for its body. Inherits the full
 * document surface ({@link Document.rename}, move, delete, restore, events)
 * and adds task-specific state.
 */
export class Task extends Document {
  /** A handle to a task by document id. Details load on first access. */
  static byId(client: MacroClient, id: string): Task {
    return new Task(client, id);
  }

  /**
   * Create a task, with its initiative, assignees, start and due dates and
   * CRM customer in the same request. The task starts Not started.
   */
  static async create(
    client: MacroClient,
    opts: {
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
       * person gives is in their time zone unless they name another: build the
       * Date with that zone's UTC offset on that date.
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
    },
  ): Promise<Task> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'tasks.create takes an options object, { name, markdown, ... }.',
      );
    rejectUnknownOptions('tasks.create', opts, {
      name: true,
      markdown: true,
      project: true,
      initiative: true,
      assignees: true,
      dueDate: true,
      startDate: true,
      withTimes: true,
      customer: true,
      team: true,
      shareWithTeam: true,
    });
    if (typeof opts.name !== 'string' || !opts.name.trim())
      throw new MacroError('tasks.create needs `name`, the task title.');
    if (Object.hasOwn(opts, 'customer') && opts.customer == null)
      throw new MacroError(
        `tasks.create got no \`customer\`: ${NO_CRM_RECORD}, or leave \`customer\` out.`,
      );
    const { documentId } = unwrap(
      await client.storage.createTaskHandler({
        body: {
          taskName: opts.name,
          markdown: opts.markdown ?? null,
          projectId: opts.project?.id ?? null,
          teamId: opts.team?.id ?? null,
          shareWithTeam: opts.shareWithTeam,
          propertyValues: await initialProperties(client, opts),
        },
      }),
    );
    return new Task(client, documentId);
  }

  /**
   * Names and state of many tasks, one request per 100 tasks (the most one
   * preview request may name), in the order given. Tasks that no longer exist
   * or that the caller may not read are left out.
   */
  static async summaries(
    client: MacroClient,
    tasks: Task[],
  ): Promise<TaskSummary[]> {
    const found = new Map<string, DocumentPreviewData>();
    for (let start = 0; start < tasks.length; start += PREVIEW_BATCH_SIZE) {
      const batch = tasks.slice(start, start + PREVIEW_BATCH_SIZE);
      const { previews } = unwrap(
        await client.storage.getBatchPreviewHandler({
          body: { document_ids: batch.map((task) => task.id) },
        }),
      );
      for (const preview of previews)
        if (preview.type === 'access') found.set(preview.document_id, preview);
    }
    return tasks.flatMap((task) => {
      const preview = found.get(task.id);
      if (!preview) return [];
      return [
        {
          task,
          name: preview.document_name,
          owner: User.byId(client, preview.owner),
          updatedAt: preview.updated_at ?? undefined,
          completed:
            preview.sub_type?.type === 'task' && preview.sub_type.is_completed,
        },
      ];
    });
  }

  /**
   * Existing tasks of the caller or their team that look like the same work
   * as a task with this title and body, most similar first. Creates and
   * changes nothing; check it before creating a task.
   */
  static async findSimilar(
    client: MacroClient,
    opts: { title: string; body?: string },
  ): Promise<SimilarTask[]> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'tasks.findSimilar takes an options object, { title, body }.',
      );
    rejectUnknownOptions('tasks.findSimilar', opts, {
      title: true,
      body: true,
    });
    if (typeof opts.title !== 'string' || !opts.title.trim())
      throw new MacroError(
        'tasks.findSimilar needs `title`, the title of the task you would create.',
      );
    const { results } = unwrap(
      await client.storage.taskSimilaritySearchHandler({
        body: { taskName: opts.title, markdown: opts.body ?? null },
      }),
    );
    return results.map((result) => ({
      task: new Task(client, result.taskId),
      name: result.taskName,
      similarity: result.vectorScore,
    }));
  }

  /**
   * The tasks the GitHub pull request at `url` references (as `MACRO-<id>` in
   * its text, branch, or comments), oldest link first. Empty when the caller
   * cannot see the pull request; tasks the caller cannot open still appear.
   */
  static async forPullRequest(
    client: MacroClient,
    url: string,
  ): Promise<Task[]> {
    const githubKey = pullRequestKey(url);
    const { pullRequests } = unwrap(
      await client.storage.getGithubPullRequestTasks({
        body: { githubKeys: [githubKey] },
      }),
    );
    return (pullRequests[0]?.taskIds ?? []).map((id) => new Task(client, id));
  }

  /**
   * Whether the task is completed (its Status is in the completed category);
   * `undefined` if the document is not a task.
   *
   * @readonly
   */
  async completed(): Promise<boolean | undefined> {
    const { subType } = await this.detail.get();
    if (subType !== 'task') return undefined;
    const properties = await this.properties();
    const status = properties.find(
      (p) => p.definition.id === STATUS_PROPERTY_ID,
    );
    const value = status?.value;
    if (value?.type !== 'SelectOption') return false;
    return (status?.options ?? []).some(
      (option) =>
        value.value.includes(option.id) && option.group === 'completed',
    );
  }

  /**
   * Sets the task's Status: `backlog`, `not_started`, `in_progress`,
   * `in_review`, `completed`, `canceled` or `duplicate`.
   *
   * @write
   * @idempotent
   */
  async setStatus(status: TaskStatus): Promise<void> {
    await this.setProperty(
      PropertyDefinition.byId(this.client, STATUS_PROPERTY_ID),
      { type: 'select_option', option_id: STATUS_OPTION_IDS[status] },
    );
  }

  /**
   * Links the task to the CRM company or contact it is for, replacing every company and contact it had; a contact also sets its company, and `null` unlinks both.
   * The task is listed on that record's Tasks tab. Link a task to a CRM
   * record this way, never through a property you create.
   *
   * @write
   * @idempotent
   */
  async setCustomer(customer: Company | Contact | null): Promise<void> {
    if (customer === undefined)
      throw new MacroError(
        `task.setCustomer got no CRM record: ${NO_CRM_RECORD}, or pass null to unlink.`,
      );
    const values = await customerValues('task.setCustomer', customer);
    await this.setProperty(
      PropertyDefinition.byId(this.client, COMPANIES_PROPERTY_ID),
      values.companies,
    );
    await this.setProperty(
      PropertyDefinition.byId(this.client, CONTACTS_PROPERTY_ID),
      values.contacts,
    );
  }

  /**
   * Add blockers to this task without replacing other blockers.
   * @write
   * @idempotent
   */
  async addBlockers(blockers: Task[]): Promise<void> {
    await this.updateDependencies(DEPENDS_ON_PROPERTY_ID, blockers, []);
  }

  /**
   * Remove blockers from this task without replacing other blockers.
   * @write
   * @idempotent
   */
  async removeBlockers(blockers: Task[]): Promise<void> {
    await this.updateDependencies(DEPENDS_ON_PROPERTY_ID, [], blockers);
  }

  /**
   * Block dependent tasks without replacing other dependents.
   * @write
   * @idempotent
   */
  async addDependents(dependents: Task[]): Promise<void> {
    await this.updateDependencies(BLOCKING_PROPERTY_ID, dependents, []);
  }

  /**
   * Unblock dependent tasks without replacing other dependents.
   * @write
   * @idempotent
   */
  async removeDependents(dependents: Task[]): Promise<void> {
    await this.updateDependencies(BLOCKING_PROPERTY_ID, [], dependents);
  }

  private async updateDependencies(
    propertyId: string,
    add: Task[],
    remove: Task[],
  ): Promise<void> {
    unwrap(
      await this.client.properties.setEntityProperty({
        path: {
          entity_type: 'DOCUMENT',
          entity_id: this.id,
          property_id: propertyId,
        },
        body: {
          add_ids: add.map((task) => task.id),
          remove_ids: remove.map((task) => task.id),
        },
      }),
    );
  }

  /**
   * The task's Priority: `low`, `medium`, `high` or `urgent`; `undefined`
   * when it has none, or the document is not a task.
   *
   * @readonly
   */
  async priority(): Promise<TaskPriority | undefined> {
    const { subType } = await this.detail.get();
    if (subType !== 'task') return undefined;
    const value = (await this.properties()).find(
      (p) => p.definition.id === PRIORITY_PROPERTY_ID,
    )?.value;
    if (value?.type !== 'SelectOption') return undefined;
    return TASK_PRIORITIES.find((priority) =>
      value.value.includes(PRIORITY_OPTION_IDS[priority]),
    );
  }

  /**
   * Sets the task's Priority: `low`, `medium`, `high` or `urgent`.
   *
   * @write
   * @idempotent
   */
  async setPriority(priority: TaskPriority): Promise<void> {
    await this.setProperty(
      PropertyDefinition.byId(this.client, PRIORITY_PROPERTY_ID),
      { type: 'select_option', option_id: PRIORITY_OPTION_IDS[priority] },
    );
  }

  /**
   * The task's team slug, such as `DB-245`, the short name to put in git
   * branch names. It is the slug of the team the task is numbered in, then
   * the task's number in that team; `documents.byTeamSlug` resolves a slug of
   * the caller's current team back to its task. `undefined` when the task has
   * no team number, or that team is not one of the caller's. `branchName()`
   * suggests a whole branch name, but takes its prefix from the caller's first
   * team, so it can differ from this slug.
   *
   * @readonly
   */
  async slug(): Promise<string | undefined> {
    const { teamId, teamTaskId } = await this.detail.get();
    if (!teamId || !teamTaskId) return undefined;

    const teams = await Team.list(this.client);
    const taskTeam = teams.find((team) => team.id === teamId);
    if (!taskTeam) return undefined;

    return `${await taskTeam.slug()}-${teamTaskId}`;
  }

  /**
   * Log time you spent on this task, as yourself; needs edit access, and an
   * entry is at most 24 hours. `date` is the day in your own calendar
   * (`YYYY-MM-DD`, today in UTC when omitted). The task's Time logged grows by
   * `minutes`.
   *
   * @example
   * await task.logTime({ minutes: 90, date: '2026-11-20', note: 'Review' });
   *
   * @experimental enable-time-tracking
   * @write
   */
  logTime(opts: LogTimeOptions): Promise<TimeEntry> {
    return logTime(this.client, this, opts);
  }

  /**
   * Everyone's time entries on this task, newest day first, auto-paginated;
   * `maxItems` caps the total.
   *
   * @readonly
   */
  timeEntries(opts?: TimeEntriesOptions): AsyncGenerator<TimeEntry> {
    return timeEntries(this.client, this, opts);
  }

  /**
   * The task's Time logged: the minutes of all its entries.
   *
   * @readonly
   */
  timeLogged(): Promise<number> {
    return timeLogged(this.client, this);
  }

  /**
   * Start your timer on this task, first stopping and saving any timer you
   * have running, on this task too (`stopped`); check `macro.time.timer()`
   * first. One that ran under half a minute is dropped without an entry.
   * Needs edit access. A running timer past 8 hours throws
   * `TimerOverLimitError` instead, naming that timer to resolve first. To
   * work from one of your planned sessions, start it from the session
   * (`plannedSession.startTimer()`), so the entry replaces it.
   *
   * @experimental enable-time-tracking
   * @write
   */
  startTimer(opts?: StartTimerOptions): Promise<TimerStart> {
    return startTimer(this.client, this, opts);
  }

  /**
   * Set aside time to work on this task later, as yourself: a planned session
   * from `start` to `end` (1 minute to 24 hours), private to you. It is not
   * logged time and never changes the task's Start or Due date. Needs edit
   * access. `remove()` on the session it returns undoes the plan, and
   * `plannedSessions()` finds it later.
   *
   * @example
   * // 2-4 pm on December 4 for a user in New York (UTC-5 that day).
   * await task.planTime({
   *   start: new Date('2026-12-04T14:00:00-05:00'),
   *   end: new Date('2026-12-04T16:00:00-05:00'),
   * });
   *
   * @experimental enable-time-tracking
   * @write
   */
  planTime(opts: PlanTimeOptions): Promise<PlannedSession> {
    return planTime(this.client, this, opts);
  }

  /**
   * Your planned sessions on this task, earliest start first, auto-paginated;
   * `maxItems` caps the total. Nobody else's are visible.
   *
   * @readonly
   */
  plannedSessions(
    opts?: PlannedSessionsOptions,
  ): AsyncGenerator<PlannedSession> {
    return plannedSessions(this.client, this, opts);
  }

  /**
   * The task's URL in the Macro web app.
   *
   * @readonly
   */
  override webUrl(): string {
    return `${this.client.webAppUrl}/app/task/${this.id}`;
  }

  /** Search tasks by name and content, most relevant first, auto-paginated; `maxItems` caps the total. */
  static search = entitySearch({
    filters: { document_filters: { sub_types: ['task'], task_filters: {} } },
    type: 'document',
    make: (client, hit) =>
      new Task(client, hit.document_id).withListed(searchHitDetail(hit)),
  });

  /**
   * An inline chip linking to this task.
   *
   * @readonly
   */
  override toMention(): MentionPart {
    return {
      tag: wrapXml('m-document-mention', {
        documentId: this.id,
        documentName:
          this.detail.peek()?.documentName ??
          this.detail.listedField('documentName') ??
          '',
        blockName: 'task',
        blockParams: {},
      }),
      mention: { entity_type: 'document', entity_id: this.id },
    };
  }

  /**
   * A card for this task: its status, assignees and due date.
   *
   * @readonly
   */
  toCard(): MentionPart {
    return documentCard(
      { documentId: this.id, documentName: '', blockName: 'task' },
      { entity_type: 'document', entity_id: this.id },
    );
  }
}

const CALENDAR_DAY = /^\d{4}-\d{2}-\d{2}$/;

function dateValue(date: Date | string, withTime: boolean | undefined) {
  if (typeof date === 'string') return dayValue(date, withTime);
  return {
    type: 'date' as const,
    value: date.toISOString(),
    ...(withTime ? { has_time: true } : {}),
  };
}

/** A `YYYY-MM-DD` day, stored as that date at 00:00 UTC. */
function dayValue(day: string, withTime: boolean | undefined) {
  const value = `${day}T00:00:00.000Z`;
  const parsed = new Date(value);
  if (
    !CALENDAR_DAY.test(day) ||
    Number.isNaN(parsed.getTime()) ||
    parsed.toISOString() !== value
  )
    throw new MacroError(
      `tasks.create takes a task date as a Date or a 'YYYY-MM-DD' day, not '${day}'.`,
    );
  if (withTime)
    throw new MacroError(
      `tasks.create's \`withTimes\` needs Date values; '${day}' is a whole day.`,
    );
  return { type: 'date' as const, value };
}

/**
 * A task created without `assignees` is the creating person's: for an agent,
 * the person it acts for, never the agent, which would start working on it.
 * A bot acting for its team has no person and leaves the task unassigned.
 */
async function defaultAssignees(client: MacroClient): Promise<User[]> {
  const person = await client.actingUser();
  return person ? [person] : [];
}

/**
 * Property values for a new task, or `null` to keep the service's defaults
 * (creator assigned, Not started). Sending any value replaces those defaults,
 * so the defaults are spelled out here.
 */
async function initialProperties(
  client: MacroClient,
  opts: Parameters<typeof Task.create>[1],
): Promise<PropertyInput[] | null> {
  if (
    !opts.initiative &&
    !opts.assignees &&
    !opts.dueDate &&
    !opts.startDate &&
    !opts.customer
  )
    return null;
  const customer = opts.customer
    ? await customerValues('tasks.create', opts.customer)
    : {};
  const assignees = opts.assignees ?? (await defaultAssignees(client));
  const values: PropertyInput[] = [
    {
      propertyId: STATUS_PROPERTY_ID,
      value: { type: 'select_option', option_id: NOT_STARTED_STATUS_OPTION_ID },
    },
  ];
  if (assignees.length > 0) {
    values.push({
      propertyId: ASSIGNEES_PROPERTY_ID,
      value: {
        type: 'multi_entity_reference',
        references: assignees.map((user) => ({
          entity_id: user.id,
          entity_type: 'USER',
        })),
      },
    });
  }
  if (opts.initiative) {
    values.push({
      propertyId: PROJECT_PROPERTY_ID,
      value: {
        type: 'entity_reference',
        reference: { entity_id: opts.initiative.id, entity_type: 'INITIATIVE' },
      },
    });
  }
  if (opts.dueDate) {
    values.push({
      propertyId: DUE_DATE_PROPERTY_ID,
      value: dateValue(opts.dueDate, opts.withTimes),
    });
  }
  if (opts.startDate) {
    values.push({
      propertyId: START_DATE_PROPERTY_ID,
      value: dateValue(opts.startDate, opts.withTimes),
    });
  }
  if (customer.companies) {
    values.push({
      propertyId: COMPANIES_PROPERTY_ID,
      value: customer.companies,
    });
  }
  if (customer.contacts) {
    values.push({ propertyId: CONTACTS_PROPERTY_ID, value: customer.contacts });
  }
  return values;
}

/** Why a CRM lookup handed a customer method nothing, and what to do instead. */
const NO_CRM_RECORD =
  'crm.contactByEmail and crm.companyByDomain return undefined when nothing matches; create the record with crm.createContact or crm.createCompany first';

/**
 * A task's Companies and Contacts values for its customer, as the task
 * composer's Customer / Contact pick sets them: a company leaves Contacts
 * empty, and a contact also sets the company it belongs to.
 */
async function customerValues(
  method: string,
  customer: Company | Contact | null,
): Promise<{ companies?: SetPropertyValue; contacts?: SetPropertyValue }> {
  if (customer === null) return {};
  if (customer instanceof Company)
    return { companies: recordReferences([customer]) };
  if (customer instanceof Contact) {
    const company = await customer.company();
    return {
      companies: company ? recordReferences([company]) : undefined,
      contacts: recordReferences([customer]),
    };
  }
  throw new MacroError(
    `${method} takes a CRM company or contact, such as one from crm.companyByDomain, crm.searchCompanies, crm.contactByEmail or crm.searchContacts.`,
  );
}

function recordReferences(records: (Company | Contact)[]): SetPropertyValue {
  return {
    type: 'multi_entity_reference',
    references: records.map((record) => record.propertyReference()),
  };
}
