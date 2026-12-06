import type {
  BulkUpdateEntityPropertyOptionsResponse,
  EntityPropertyWithDefinition,
  PropertyTargetReference,
  SetPropertyValue,
} from '../../../generated/properties/types.gen';
import type {
  CreateInitiativeRequest,
  EntityAppearance,
  InitiativeActivityCursor,
  InitiativeDetail,
} from '../../../generated/storage/types.gen';
import type { RichMessage } from '../../mentions';
import { iterate, paginate, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Agent } from '../agents/agent';
import { AGENT_PROPERTY_ID, agentIn, agentValue } from '../agents/agent-field';
import {
  deleteEntityProperty,
  MacroEntity,
  type Propertied,
  type PropertyOptionDelta,
  readEntityProperties,
  setEntityProperty,
  updateEntityPropertyOptions,
} from '../entity';
import {
  DiscussionComment,
  type DiscussionParent,
  type DiscussionThread,
  listDiscussionThreads,
  postDiscussionComment,
} from '../messages/discussion';
import {
  MessageThread,
  type TimelineOptions,
  timeline,
} from '../messages/thread';
import { PropertyDefinition } from '../properties/property-definition';
import { EntityAccess } from '../sharing/access';
import {
  type SharePermissionOptions,
  sharePermissionBody,
} from '../sharing/permissions';
import { Task } from '../tasks/task';
import {
  readTimeExport,
  readTimeSummary,
  type TimeExport,
  type TimePeriodOptions,
  type TimeSummary,
  type TimeSummaryOptions,
} from '../time/report';
import { User } from '../users/user';

/** Initiative creation settings. */
export interface InitiativeOptions {
  /** Initiative name. */
  name: string;
  /** Collaborative description. */
  description?: string;
  /** Members assigned to this initiative. */
  members?: User[];
  /** Initial properties. */
  propertyValues?: CreateInitiativeRequest['propertyValues'];
  /**
   * The initiative's agent: every task later created in or moved into it
   * whose own Agent is empty gets this agent, which starts working on it by
   * itself using your AI allowance.
   */
  agent?: Agent;
  /** Whether the current team can access it. */
  shareWithTeam?: boolean;
}

/** One change in an initiative's history. */
export interface InitiativeActivityEntry {
  /** Stable record id, for deduplicating entries across reads. */
  id: string;
  /** Who mechanically acted: a user, or an agent acting for one. */
  actor: User;
  /** The user the change is attributed to, the same as `actor` unless an agent acted for them. */
  subject: User;
  /** Activity tag, e.g. `created`, `edited`, `property_changed`, `task_added`, `task_removed`. */
  action: string;
  /** The action's details; absent for actions this deployment does not know. */
  payload: unknown;
  /** When it happened, RFC 3339. */
  occurredAt: string;
}

/** A group of tasks and members working toward an outcome. */
export class Initiative
  extends MacroEntity<InitiativeDetail>
  implements Propertied
{
  /** How entity-addressed APIs identify this entity's type. */
  readonly entityType = 'initiative';

  /** Access requests and direct user grants. */
  readonly access = new EntityAccess(this.client, 'initiative', this);

  /**
   * The initiative's URL in the Macro web app; hand it to users as the link.
   *
   * @readonly
   */
  webUrl(): string {
    return `${this.client.webAppUrl}/app/initiative/${this.id}`;
  }

  /** Identity, loaded detail and {@link webUrl}, so serialized handles carry their link. */
  override toJSON() {
    return { ...super.toJSON(), url: this.webUrl() };
  }

  /** Construct a lazy initiative handle. */
  static byId(client: MacroClient, id: string): Initiative {
    return new Initiative(client, id);
  }

  /** Seed from an initiative detail response. */
  static from(client: MacroClient, record: InitiativeDetail): Initiative {
    return new Initiative(client, record.id, record);
  }

  protected async fetch(): Promise<InitiativeDetail> {
    return unwrap(
      await this.client.storage.getInitiative({
        path: { initiative_id: this.id },
      }),
    );
  }

  /** Display name. */
  readonly name = this.field('name');

  /** Shared icon and color overrides. */
  readonly appearance = this.field('appearance');

  /**
   * Replace shared appearance. Pass {} to reset both overrides.
   *
   * @write
   * @idempotent
   */
  setAppearance(appearance: EntityAppearance): Promise<EntityAppearance> {
    return this.mutate((client) =>
      client.storage.setInitiativeAppearance({
        path: { initiative_id: this.id },
        body: appearance,
      }),
    );
  }

  /** Owner. */
  readonly owner = this.mappedField('ownerId', (id) =>
    User.byId(this.client, id),
  );

  /** Assigned members. */
  readonly members = this.mappedField('memberIds', (ids) =>
    ids.map((id) => User.byId(this.client, id)),
  );

  /**
   * Tasks in this initiative. For their names, pass them to
   * `macro.tasks.summaries` (one request) instead of calling `name()` on each.
   */
  readonly tasks = this.mappedField('taskIds', (ids) =>
    ids.map((id) => Task.byId(this.client, id)),
  );

  /** Current user's access. */
  readonly accessLevel = this.field('userAccessLevel');

  /** Sharing configuration. */
  readonly sharePermissions = this.field('sharePermission');

  /**
   * The description as Macro's lossless Markdown, with chips, tables and other
   * rich content as `<m-*>` tags; empty while no one has opened or written it.
   *
   * @readonly
   */
  async description(): Promise<string> {
    return unwrap(
      await this.client.storage.getInitiativeDescription({
        path: { initiative_id: this.id },
      }),
    ).markdown;
  }

  /** The initiative this discussion hangs off. */
  private get commentParent(): DiscussionParent {
    return { type: 'initiative', id: this.id };
  }

  /**
   * The discussion's comment threads, each with its comments, newest thread first.
   *
   * @readonly
   */
  async comments(): Promise<DiscussionThread[]> {
    return listDiscussionThreads(this.client, this.commentParent);
  }

  /**
   * Start a new thread in the discussion; reply to a thread with
   * {@link DiscussionComment.reply} on one of its comments.
   *
   * @param body - Plain text, or a rich body composed with {@link msg}.
   *
   * @write
   */
  async comment(body: string | RichMessage): Promise<DiscussionComment> {
    return postDiscussionComment(this.client, this.commentParent, body);
  }

  /**
   * A handle to one of the discussion's comments by id.
   *
   * @readonly
   */
  commentById(id: string): DiscussionComment {
    return DiscussionComment.byId(this.client, this.commentParent, id);
  }

  /**
   * A discussion thread, to resolve or delete it.
   *
   * @readonly
   */
  messageThreadById(id: string): MessageThread {
    return MessageThread.byId(
      this.client,
      { type: 'initiative', entity: this },
      id,
    );
  }

  /**
   * A mixed page of discussion comments and activity.
   *
   * @readonly
   */
  timelinePage(selection?: TimelineOptions<DiscussionComment>) {
    return timeline(
      this.client,
      { type: 'initiative', entity: this },
      (record) =>
        DiscussionComment.from(this.client, this.commentParent, record),
      selection,
    );
  }

  /**
   * Update the name, membership or sharing configuration.
   *
   * @write
   * @idempotent
   */
  async update(options: {
    name?: string;
    members?: User[];
    sharePermission?: SharePermissionOptions;
  }): Promise<void> {
    await this.mutate((c) =>
      c.storage.updateInitiative({
        path: { initiative_id: this.id },
        body: {
          name: options.name,
          memberIds: options.members?.map((u) => u.id),
          sharePermission: options.sharePermission
            ? sharePermissionBody(options.sharePermission)
            : undefined,
        },
      }),
    );
  }

  /**
   * The initiative's agent (its Agent field), or `undefined` when it has none.
   *
   * @readonly
   */
  async agent(): Promise<Agent | undefined> {
    return agentIn(this.client, await this.properties());
  }

  /**
   * Sets the initiative's agent, replacing any other; `null` clears it. From
   * then on every task created in or moved into the initiative whose own
   * Agent is empty gets this agent, which starts working on it by itself
   * using your AI allowance. Tasks already in the initiative are not
   * touched, neither when an agent is set nor when it is cleared.
   *
   * @write
   * @idempotent
   */
  async setAgent(agent: Agent | null): Promise<void> {
    await setEntityProperty(
      this.client,
      this.propertyReference(),
      PropertyDefinition.byId(this.client, AGENT_PROPERTY_ID),
      agent ? agentValue(agent) : undefined,
    );
  }

  /**
   * This initiative's reference for bulk property operations.
   *
   * @readonly
   */
  propertyReference(): PropertyTargetReference {
    return { entity_type: 'INITIATIVE', entity_id: this.id };
  }

  /**
   * The properties set on this initiative (Status, Priority, Assignees, Agent,
   * dates, Companies, Contacts and custom ones), each with its definition, value, and options.
   *
   * @readonly
   */
  properties(opts?: {
    includeMetadata?: boolean;
  }): Promise<EntityPropertyWithDefinition[]> {
    return readEntityProperties(this.client, this.propertyReference(), opts);
  }

  /**
   * Set a property value on this initiative, as on a task, or attach the
   * property without a value when `value` is omitted.
   *
   * Link it to the companies and people it is for through the system
   * Companies and Contacts properties: a `multi_entity_reference` value of
   * `COMPANY` or `CONTACT` references, which replaces the whole list.
   *
   * @example
   * ```ts
   * const definitions = await macro.properties.list({
   *   scope: 'system',
   *   forEntityType: 'INITIATIVE',
   * });
   * const names = await Promise.all(definitions.map((d) => d.displayName));
   * await initiative.setProperty(definitions[names.indexOf('Companies')], {
   *   type: 'multi_entity_reference',
   *   references: [{ entity_type: 'COMPANY', entity_id: company.id }],
   * });
   * ```
   *
   * @write
   * @idempotent
   */
  setProperty(
    property: PropertyDefinition,
    value?: SetPropertyValue,
  ): Promise<void> {
    return setEntityProperty(
      this.client,
      this.propertyReference(),
      property,
      value,
    );
  }

  /**
   * Apply multi-select option deltas atomically across this initiative's properties.
   *
   * @write
   * @idempotent
   * @mcp-exclude Takes a handle built from a listing record, which an MCP call can't reference.
   */
  updatePropertyOptions(
    changes: PropertyOptionDelta[],
  ): Promise<BulkUpdateEntityPropertyOptionsResponse> {
    return updateEntityPropertyOptions(
      this.client,
      this.propertyReference(),
      changes,
    );
  }

  /**
   * Clear one property's value on this initiative, given its {@link properties}
   * entry; the initiative itself and the property's definition are kept.
   *
   * @destructive
   * @idempotent
   */
  deleteProperty(assignment: EntityPropertyWithDefinition): Promise<void> {
    return deleteEntityProperty(this.client, assignment);
  }

  /**
   * Everyone's time on this project's tasks over a period of at most 366
   * days, grouped by person, task or day, each group optionally split by
   * `thenBy`; only tasks you can see count, people who left the team included.
   *
   * @example
   * ```ts
   * // November by person, each person's time split by task.
   * const month = await initiative.timeSummary({
   *   from: '2026-11-01',
   *   to: '2026-11-30',
   *   groupBy: 'person',
   *   thenBy: 'task',
   * });
   * ```
   *
   * @readonly
   */
  timeSummary(opts: TimeSummaryOptions): Promise<TimeSummary> {
    return readTimeSummary(
      this.client,
      'initiative.timeSummary',
      { scope: 'project', initiative: this },
      opts,
    );
  }

  /**
   * This project's time entries over a period of at most 366 days as CSV
   * text for invoicing, at most 10,000 entries; only tasks you can see count.
   *
   * @readonly
   */
  exportTimeCsv(opts: TimePeriodOptions): Promise<TimeExport> {
    return readTimeExport(
      this.client,
      'initiative.exportTimeCsv',
      { scope: 'project', initiative: this },
      opts,
    );
  }

  /**
   * This initiative's history, newest first, auto-paginated (`maxItems` caps the total): creation, edits,
   * property changes and tasks added or removed, optionally within
   * `[after, before)`.
   *
   * Task entries appear only for tasks you can currently view.
   *
   * @example
   * const since = new Date(Date.now() - 7 * 24 * 60 * 60 * 1000);
   * for await (const entry of initiative.activity({ after: since })) {
   *   console.log(entry.occurredAt, entry.action, await entry.actor.name());
   * }
   *
   * @readonly
   */
  activity(
    window: {
      after?: Date | string;
      before?: Date | string;
      maxItems?: number;
    } = {},
  ): AsyncGenerator<InitiativeActivityEntry> {
    const after = timestamp(window.after);
    const before = timestamp(window.before);
    return iterate(
      'initiative.activity',
      window,
      { after: true, before: true },
      () =>
        paginate<InitiativeActivityEntry, InitiativeActivityCursor>(
          async (cursor) => {
            const page = unwrap(
              await this.client.storage.getInitiativeActivity({
                path: { initiative_id: this.id },
                query: {
                  after,
                  before,
                  cursorOccurredAt: cursor?.occurredAt,
                  cursorId: cursor?.id,
                },
              }),
            );
            return {
              items: page.records.map((record) => ({
                id: record.id,
                actor: User.byId(this.client, record.actorId),
                subject: User.byId(this.client, record.subjectId),
                action: record.action,
                payload: record.actionPayload ?? undefined,
                occurredAt: record.occurredAt,
              })),
              nextCursor: page.nextCursor,
            };
          },
        ),
    );
  }

  /**
   * Delete this initiative.
   *
   * @destructive
   * @idempotent
   */
  async delete(): Promise<void> {
    await this.mutate((c) =>
      c.storage.deleteInitiative({ path: { initiative_id: this.id } }),
    );
  }
}

function timestamp(value: Date | string | undefined): string | undefined {
  return value instanceof Date ? value.toISOString() : value;
}
