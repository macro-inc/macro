import type {
  ProjectTemplateConfiguration,
  ProjectTemplate as ProjectTemplateRecord,
  StarterTask,
  TemplateDates,
} from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { Agent } from '../agents/agent';
import { MacroEntity } from '../entity';
import { Initiative } from '../initiatives/initiative';
import { PropertyDefinition } from '../properties/property-definition';
import {
  TaskTemplate,
  type TaskTemplateProperty,
  templateConfiguration,
} from '../task-templates/task-template';
import { Task } from '../tasks/task';
import { Team } from '../teams/team';
import { User } from '../users/user';

/** A starter's assignee, selected at application time. */
export type StarterAssignee =
  | { kind: 'unassigned' }
  | { kind: 'lead' }
  | { kind: 'person'; user: User };

/** A starter's task defaults with property-definition handles. */
export interface ProjectStarterConfiguration {
  title?: string;
  shareWithTeam?: boolean;
  dates?: TemplateDates;
  descriptionMarkdown?: string;
  properties?: readonly TaskTemplateProperty[];
}

/** A task blueprint with an optional reusable task-template reference. */
export interface ProjectStarterTask {
  assignee: StarterAssignee;
  /**
   * The task's own agent, which starts working on it when the template is
   * applied, on the applier's AI allowance. Left out, the task takes the
   * project's agent (its Agent property default), if the template has one.
   */
  agent?: Agent;
  taskTemplate?: TaskTemplate;
  configuration: ProjectStarterConfiguration;
}

/** Project defaults and ordered task blueprints. */
export interface ProjectTemplateOptions {
  title?: string;
  shareWithTeam?: boolean;
  dates?: TemplateDates;
  descriptionMarkdown?: string;
  properties?: readonly TaskTemplateProperty[];
  starterTasks?: readonly ProjectStarterTask[];
}

/** Fields for a new personal or team project template. */
export interface CreateProjectTemplateOptions extends ProjectTemplateOptions {
  /** Reuse this UUID with identical input when retrying creation. */
  idempotencyKey?: string;
  name: string;
  team?: Team;
}

/** Replacement fields; omitted fields retain their stored value. */
export interface UpdateProjectTemplateOptions extends ProjectTemplateOptions {
  name?: string;
}

function starterWire(starter: ProjectStarterTask): StarterTask {
  return {
    assignee:
      starter.assignee.kind === 'person'
        ? { kind: 'person', user_id: starter.assignee.user.id }
        : { kind: starter.assignee.kind },
    ...(starter.agent ? { agent: `bot|${starter.agent.id}` } : {}),
    taskTemplateId: starter.taskTemplate?.id,
    configuration: templateConfiguration(
      starter.configuration.properties ?? [],
      starter.configuration.descriptionMarkdown ?? '',
      starter.configuration.title,
      starter.configuration.shareWithTeam,
      starter.configuration.dates,
    ),
  };
}

export function starterHandle(
  client: MacroClient,
  starter: StarterTask,
): ProjectStarterTask {
  return {
    assignee:
      starter.assignee.kind === 'person'
        ? { kind: 'person', user: User.byId(client, starter.assignee.user_id) }
        : { kind: starter.assignee.kind },
    agent: starter.agent?.startsWith('bot|')
      ? Agent.byId(client, starter.agent.slice('bot|'.length))
      : undefined,
    taskTemplate: starter.taskTemplateId
      ? TaskTemplate.byId(client, starter.taskTemplateId)
      : undefined,
    configuration: {
      title: starter.configuration.title ?? undefined,
      shareWithTeam: starter.configuration.shareWithTeam ?? undefined,
      dates: starter.configuration.dates ?? undefined,
      descriptionMarkdown: starter.configuration.descriptionMarkdown,
      properties: starter.configuration.propertyIds.map((id) => ({
        property: PropertyDefinition.byId(client, id),
        defaultValue: starter.configuration.defaults?.find(
          (item) => item.propertyId === id,
        )?.value,
      })),
    },
  };
}

export function projectTemplateConfiguration(
  options: ProjectTemplateOptions,
): ProjectTemplateConfiguration {
  return {
    ...templateConfiguration(
      options.properties ?? [],
      options.descriptionMarkdown ?? '',
      options.title,
      options.shareWithTeam,
      options.dates,
    ),
    starterTasks: options.starterTasks?.map(starterWire) ?? [],
  };
}

/** Application progress includes stable handles even when starter creation partially fails. */
export interface ProjectTemplateApplication {
  state: 'complete' | 'partial_failure';
  templateRevision: number;
  project: Initiative;
  projectCreated: boolean;
  createdTasks: Task[];
  completedTasks: number;
  totalTasks: number;
  /**
   * Agents the template names that you may not put to work (another
   * person's private agent, a team's you aren't in, a deleted one), left off
   * the project (no `task`) or a starter task so the rest is still created.
   */
  skippedAgents: { agent: Agent; task?: Task }[];
}

/** Project defaults and starter tasks owned by a person or team. */
export class ProjectTemplate extends MacroEntity<ProjectTemplateRecord> {
  /** Construct a lazy project-template handle. */
  static byId(client: MacroClient, id: string): ProjectTemplate {
    return new ProjectTemplate(client, id);
  }

  /** Seed a template handle from a create or list response. */
  static from(
    client: MacroClient,
    record: ProjectTemplateRecord,
  ): ProjectTemplate {
    return new ProjectTemplate(client, record.id, record);
  }

  protected async fetch(): Promise<ProjectTemplateRecord> {
    return unwrap(
      await this.client.storage.getProjectTemplate({ path: { id: this.id } }),
    );
  }

  /** Template name. */
  readonly name = this.field('name');
  /** Current revision; stale updates and deletes fail. */
  readonly revision = this.field('revision');
  /** Whether the caller can update or delete this template. */
  readonly canManage = this.field('canManage');
  /** Default project name. */
  readonly title = this.mappedField(
    'configuration',
    (value) => value.title ?? undefined,
  );
  /** Default project sharing. */
  readonly shareWithTeam = this.mappedField(
    'configuration',
    (value) => value.shareWithTeam ?? undefined,
  );
  /** Tagged fixed, relative, or null date defaults. */
  readonly dates = this.mappedField(
    'configuration',
    (value) => value.dates ?? undefined,
  );
  /** Description inserted when the new project description is blank. */
  readonly descriptionMarkdown = this.mappedField(
    'configuration',
    (value) => value.descriptionMarkdown,
  );
  /** Original creator, if the account still exists. */
  readonly creator = this.mappedField('creatorId', (id) =>
    id ? User.byId(this.client, id) : undefined,
  );
  /** Personal owner, absent on team templates. */
  readonly owner = this.mappedField('userId', (id) =>
    id ? User.byId(this.client, id) : undefined,
  );
  /** Owning team, absent on personal templates. */
  readonly team = this.mappedField('teamId', (id) =>
    id ? Team.byId(this.client, id) : undefined,
  );

  /** Selected fields, including those without a default value.
   * @readonly
   */
  async properties(): Promise<TaskTemplateProperty[]> {
    const { configuration: value } = await this.detail.get();
    const defaults = new Map(
      value.defaults?.map((item) => [item.propertyId, item.value]),
    );
    return value.propertyIds.map((id) => ({
      property: PropertyDefinition.byId(this.client, id),
      defaultValue: defaults.get(id),
    }));
  }

  /** Ordered starter task blueprints with task-template and assignee handles.
   * @readonly
   */
  async starterTasks(): Promise<ProjectStarterTask[]> {
    const { configuration: value } = await this.detail.get();
    return (value.starterTasks ?? []).map((starter) =>
      starterHandle(this.client, starter),
    );
  }

  /** Update a managed template against the observed revision; read a fresh handle after a conflict.
   * @write
   */
  async update(opts: UpdateProjectTemplateOptions): Promise<void> {
    const current = await this.detail.get();
    await this.mutate((client) =>
      client.storage.updateProjectTemplate({
        path: { id: this.id },
        body: {
          revision: current.revision,
          name: opts.name ?? current.name,
          configuration: {
            ...current.configuration,
            ...(opts.properties === undefined
              ? {}
              : templateConfiguration(
                  opts.properties,
                  opts.descriptionMarkdown ??
                    current.configuration.descriptionMarkdown,
                  opts.title ?? current.configuration.title ?? undefined,
                  opts.shareWithTeam ??
                    current.configuration.shareWithTeam ??
                    undefined,
                  opts.dates ?? current.configuration.dates ?? undefined,
                )),
            title: opts.title ?? current.configuration.title,
            shareWithTeam:
              opts.shareWithTeam ?? current.configuration.shareWithTeam,
            dates: opts.dates ?? current.configuration.dates,
            descriptionMarkdown:
              opts.descriptionMarkdown ??
              current.configuration.descriptionMarkdown,
            starterTasks:
              opts.starterTasks?.map(starterWire) ??
              current.configuration.starterTasks,
          },
        },
      }),
    );
  }

  /** Delete a managed template at its observed revision without deleting created projects.
   * @destructive
   */
  async delete(): Promise<void> {
    const current = await this.detail.get();
    await this.mutate((client) =>
      client.storage.deleteProjectTemplate({
        path: { id: this.id },
        query: { revision: current.revision },
      }),
    );
  }

  /** Apply at the observed revision, or supply a saved revision to retry without fetching a deleted template. Reuse creationId and identical project fields on retry, including after partial failure.
   * @write
   * @idempotent
   */
  async apply(options: {
    creationId: string;
    revision?: number;
    timeZone: string;
    project: {
      name: string;
      description?: string;
      members?: User[];
      shareWithTeam?: boolean;
      propertyValues?: {
        property: PropertyDefinition;
        value: import('../../../generated/storage/types.gen').SetPropertyValue;
      }[];
    };
    clearedProperties?: PropertyDefinition[];
  }): Promise<ProjectTemplateApplication> {
    const revision = options.revision ?? (await this.detail.get()).revision;
    const response = unwrap(
      await this.client.storage.applyProjectTemplate({
        body: {
          templateId: this.id,
          revision,
          creationId: options.creationId,
          timeZone: options.timeZone,
          project: {
            name: options.project.name,
            description: options.project.description,
            memberIds: options.project.members?.map((member) => member.id),
            shareWithTeam: options.project.shareWithTeam,
            propertyValues: options.project.propertyValues?.map(
              ({ property, value }) => ({
                propertyDefinitionId: property.id,
                value,
              }),
            ),
          },
          clearedPropertyIds: options.clearedProperties?.map(
            (property) => property.id,
          ),
        },
      }),
    );
    return {
      state: response.state,
      templateRevision: response.templateRevision,
      project: Initiative.byId(this.client, response.projectId),
      projectCreated: response.projectCreated,
      createdTasks: response.createdTaskIds.map((id) =>
        Task.byId(this.client, id),
      ),
      completedTasks: response.completedTasks,
      totalTasks: response.totalTasks,
      skippedAgents: response.skippedAgents.map(({ agent, taskId }) => ({
        agent: Agent.byId(this.client, agent.replace(/^bot\|/, '')),
        ...(taskId ? { task: Task.byId(this.client, taskId) } : {}),
      })),
    };
  }
}
