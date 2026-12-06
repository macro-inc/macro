import type { InitiativePageRow } from '../../../generated/storage/types.gen';
import { type IterationOptions, iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { Agent } from '../agents/agent';
import { AGENT_PROPERTY_ID, agentValue } from '../agents/agent-field';
import { User } from '../users/user';
import { Initiative, type InitiativeOptions } from './initiative';

/** An initiative with the name and update time its listing already carries. */
export interface InitiativeSummary {
  initiative: Initiative;
  name: string;
  updatedAt: string;
}

/** An initiative's canonical Status. */
export type InitiativeStatus =
  | 'not_started'
  | 'in_progress'
  | 'in_review'
  | 'completed'
  | 'canceled';

/** An initiative's canonical Priority. */
export type InitiativePriority = 'low' | 'medium' | 'high' | 'urgent';

/** The system Status options, by name. */
const STATUS_OPTION_IDS: Record<InitiativeStatus, string> = {
  not_started: '00000001-0000-0000-0002-000000000001',
  in_progress: '00000001-0000-0000-0002-000000000002',
  in_review: '00000001-0000-0000-0002-000000000003',
  completed: '00000001-0000-0000-0002-000000000004',
  canceled: '00000001-0000-0000-0002-000000000005',
};

/** The system Priority options, by name. */
const PRIORITY_OPTION_IDS: Record<InitiativePriority, string> = {
  low: '00000001-0000-0000-0003-000000000001',
  medium: '00000001-0000-0000-0003-000000000002',
  high: '00000001-0000-0000-0003-000000000003',
  urgent: '00000001-0000-0000-0003-000000000004',
};

function optionName<Name extends string>(
  options: Record<Name, string>,
  property: string,
  id: string | null | undefined,
): Name | undefined {
  if (id == null) return undefined;
  const entry = Object.entries<string>(options).find(
    ([, optionId]) => optionId === id,
  );
  if (!entry) throw new Error(`Unknown ${property} option ${id}`);
  return entry[0] as Name;
}

/** Filters and order for {@link InitiativeNamespace.list}. */
export interface InitiativeListOptions extends IterationOptions {
  /** Case-insensitive substring of the name. */
  query?: string;
  /** Only initiatives with this Status. */
  status?: InitiativeStatus;
  /** Only initiatives with this Priority. */
  priority?: InitiativePriority;
  /** Only initiatives assigned to this user. */
  assignee?: User;
  /** Only initiatives whose Agent is this agent. */
  agent?: Agent;
  /** Only initiatives due at or after this time. */
  dueAfter?: Date;
  /** Only initiatives due at or before this time. */
  dueBefore?: Date;
  /** Order by last update (the default), name, or due date with undated last. */
  sort?: 'updated' | 'name' | 'due';
  /** Descending order; defaults to newest first for `updated`, ascending otherwise. */
  descending?: boolean;
  /** Page size, 1 through 100; defaults to 50. Iteration still covers every match. */
  limit?: number;
}

/** An initiative with its canonical properties and progress, as one listing row. */
export interface InitiativeListing {
  initiative: Initiative;
  name: string;
  updatedAt: string;
  /** The caller's access. */
  accessLevel: InitiativePageRow['userAccessLevel'];
  status: InitiativeStatus | undefined;
  priority: InitiativePriority | undefined;
  /** Assigned users, independent of sharing membership. */
  assignees: User[];
  /** The initiative's agent, which new tasks in it get when theirs is empty. */
  agent: Agent | undefined;
  startDate: string | undefined;
  dueDate: string | undefined;
  /** Whether the Status counts as complete. */
  completed: boolean;
  /** Tasks in the initiative that the caller can view. */
  taskCount: number;
  /** Of those, the completed ones. */
  completedTaskCount: number;
}

/**
 * Initiatives in the caller's workspace; filter them by name, status,
 * priority, assignee or due date with one `list()` iteration, which also
 * carries each one's name, properties and task progress. Read and set one
 * initiative's properties as a task's: `initiative.properties()` and
 * `initiative.setProperty()`, whose Companies and Contacts link it to the
 * companies and people it is for. An initiative's agent
 * (`initiative.setAgent`) works on every task later created in or moved into
 * it whose own Agent is empty, on the setter's AI allowance; tasks already in
 * it are never touched.
 *
 * @routing Use when grouping tasks and members into initiatives, finding initiatives by status, priority, assignee or due date, reading an initiative's description, tasks or discussion, or setting its properties, such as the companies and contacts it is for; not a single task.
 */
export class InitiativeNamespace {
  constructor(private readonly client: MacroClient) {}

  /** Construct a lazy initiative handle. */
  byId(id: string): Initiative {
    return Initiative.byId(this.client, id);
  }

  /**
   * Initiatives the caller can view that match every given filter, with their
   * name, Status, Priority, assignees, due date and progress over the tasks the
   * caller can view; most recently updated first unless `sort` says otherwise.
   * Iterate with `for await`; pages load as the loop advances, and `maxItems` caps the total.
   *
   * @readonly
   */
  list(options: InitiativeListOptions = {}): AsyncGenerator<InitiativeListing> {
    return iterate(
      'initiatives.list',
      options,
      {
        query: true,
        status: true,
        priority: true,
        assignee: true,
        agent: true,
        dueAfter: true,
        dueBefore: true,
        sort: true,
        descending: true,
        limit: true,
      },
      () => this.listPages(options),
    );
  }

  private async *listPages(
    options: InitiativeListOptions,
  ): AsyncGenerator<InitiativeListing> {
    const query = {
      query: options.query,
      status: options.status && STATUS_OPTION_IDS[options.status],
      priority: options.priority && PRIORITY_OPTION_IDS[options.priority],
      assignee: options.assignee?.id,
      agent: options.agent && `bot|${options.agent.id}`,
      dueAfter: options.dueAfter?.toISOString(),
      dueBefore: options.dueBefore?.toISOString(),
      sort: options.sort,
      descending: options.descending,
      limit: options.limit,
    };
    const rows = paginate<InitiativePageRow>(async (cursor) => {
      const page = unwrap(
        await this.client.storage.pageInitiatives({
          query: { ...query, cursor },
        }),
      );
      return { items: page.initiatives, nextCursor: page.nextCursor };
    });
    for await (const row of rows) {
      yield {
        initiative: Initiative.byId(this.client, row.id),
        name: row.name,
        updatedAt: row.updatedAt,
        accessLevel: row.userAccessLevel,
        status: optionName(STATUS_OPTION_IDS, 'Status', row.properties.status),
        priority: optionName(
          PRIORITY_OPTION_IDS,
          'Priority',
          row.properties.priority,
        ),
        assignees: row.properties.assignees.map((id) =>
          User.byId(this.client, id),
        ),
        agent: row.properties.agent?.startsWith('bot|')
          ? Agent.byId(this.client, row.properties.agent.slice('bot|'.length))
          : undefined,
        startDate: row.properties.startDate ?? undefined,
        dueDate: row.properties.dueDate ?? undefined,
        completed: row.properties.completed,
        taskCount: row.taskCount,
        completedTaskCount: row.completedTaskCount,
      };
    }
  }

  /**
   * Every accessible initiative with its name, in one request.
   *
   * @readonly
   */
  async summaries(): Promise<InitiativeSummary[]> {
    return unwrap(await this.client.storage.listInitiatives()).initiatives.map(
      (i) => ({
        initiative: Initiative.byId(this.client, i.id),
        name: i.name,
        updatedAt: i.updatedAt,
      }),
    );
  }

  /**
   * Create an initiative.
   *
   * @write
   */
  async create(options: InitiativeOptions): Promise<Initiative> {
    return Initiative.from(
      this.client,
      unwrap(
        await this.client.storage.createInitiative({
          body: {
            name: options.name,
            description: options.description,
            memberIds: options.members?.map((u) => u.id),
            shareWithTeam: options.shareWithTeam,
            propertyValues: options.agent
              ? [
                  ...(options.propertyValues ?? []).filter(
                    (value) => value.propertyDefinitionId !== AGENT_PROPERTY_ID,
                  ),
                  {
                    propertyDefinitionId: AGENT_PROPERTY_ID,
                    value: agentValue(options.agent),
                  },
                ]
              : options.propertyValues,
          },
        }),
      ),
    );
  }
}
