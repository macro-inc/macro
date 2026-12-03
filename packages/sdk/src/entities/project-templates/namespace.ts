import type { ProjectTemplateConfiguration } from '../../../generated/storage/types.gen';
import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Initiative } from '../initiatives/initiative';
import { PropertyDefinition } from '../properties/property-definition';
import type { Team } from '../teams/team';
import {
  type CreateProjectTemplateOptions,
  type ProjectStarterTask,
  ProjectTemplate,
  projectTemplateConfiguration,
  starterHandle,
} from './project-template';

/** Captured defaults and references as entity handles. */
export interface CapturedProjectTemplate {
  title?: string;
  shareWithTeam?: boolean;
  dates?: ProjectTemplateConfiguration['dates'];
  descriptionMarkdown: string;
  properties: {
    property: PropertyDefinition;
    defaultValue?: import('../../../generated/storage/types.gen').SetPropertyValue;
  }[];
  starterTasks: ProjectStarterTask[];
}

/** Reusable project fields and ordered starter tasks, owned personally or by a team.
 * @routing Use when creating, capturing, applying, or managing reusable project templates and starter tasks; not individual project edits.
 * @agent Capture an initiative to obtain reusable defaults, then create a personal or team-owned template. Starter tasks keep ordered blueprints and optional task-template references. Creation retries reuse the idempotencyKey and identical input. Application retries reuse creationId, timeZone, project input, and the template revision; partial_failure returns the same project handle and completed task handles. Update and delete use the observed revision; after a conflict, read a fresh handle. Dates retain fixed, relative, and null defaults.
 */
export class ProjectTemplateNamespace {
  constructor(private readonly client: MacroClient) {}

  /** Construct a lazy project-template handle. */
  byId(id: string): ProjectTemplate {
    return ProjectTemplate.byId(this.client, id);
  }

  /** List all personal templates and, when given, templates owned by the current team.
   * @readonly
   */
  async list(options?: { team?: Team }): Promise<ProjectTemplate[]> {
    const templates: ProjectTemplate[] = [];
    const cursors = new Set<string>();
    let after: string | undefined;
    while (true) {
      const records = unwrap(
        await this.client.storage.listProjectTemplates({
          query: { teamId: options?.team?.id, after },
        }),
      );
      const next = records.at(-1)?.id;
      if (records.length === 100 && next && cursors.has(next)) break;
      templates.push(
        ...records.map((record) => ProjectTemplate.from(this.client, record)),
      );
      if (records.length < 100 || !next) break;
      cursors.add(next);
      after = next;
    }
    return templates;
  }

  /** Create a personal or team-owned template; reuse idempotencyKey and input on retry.
   * @write
   * @idempotent
   */
  async create(
    options: CreateProjectTemplateOptions,
  ): Promise<ProjectTemplate> {
    const record = unwrap(
      await this.client.storage.createProjectTemplate({
        body: {
          id: options.idempotencyKey,
          name: options.name,
          teamId: options.team?.id,
          configuration: projectTemplateConfiguration(options),
        },
      }),
    );
    return ProjectTemplate.from(this.client, record);
  }

  /** Capture an existing project as defaults and starter tasks without saving a template.
   * @readonly
   */
  async capture(
    project: Initiative,
    options: { timeZone: string },
  ): Promise<CapturedProjectTemplate> {
    const record = unwrap(
      await this.client.storage.captureProjectTemplate({
        path: { initiative_id: project.id },
        body: options,
      }),
    );
    const defaults = new Map(
      record.defaults?.map((entry) => [entry.propertyId, entry.value]),
    );
    return {
      title: record.title ?? undefined,
      shareWithTeam: record.shareWithTeam ?? undefined,
      dates: record.dates ?? undefined,
      descriptionMarkdown: record.descriptionMarkdown,
      properties: record.propertyIds.map((id) => ({
        property: PropertyDefinition.byId(this.client, id),
        defaultValue: defaults.get(id),
      })),
      starterTasks: (record.starterTasks ?? []).map((starter) =>
        starterHandle(this.client, starter),
      ),
    };
  }
}
