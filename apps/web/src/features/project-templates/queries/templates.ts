import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableProjectTemplates } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { entityPropertyFromApi } from '@property/api/converters';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import { useUserTeamsQuery } from '@queries/team/teams';
import type { ProjectTemplate } from '@service-storage/generated/schemas/projectTemplate';
import type { ProjectTemplateConfiguration } from '@service-storage/generated/schemas/projectTemplateConfiguration';
import {
  captureProjectTemplate,
  createProjectTemplate,
  deleteProjectTemplate,
  getProjectTemplate,
  listProjectTemplates,
  updateProjectTemplate,
} from '@service-storage/project-templates';
import { useInfiniteQuery, useQueryClient } from '@tanstack/solid-query';
import { createEffect, createMemo, createSignal } from 'solid-js';
import { useTaskTemplatesQuery } from '../../task-templates/queries/templates';
import {
  templateConfiguration,
  templateContents,
} from '../../templates/queries/configuration';
import type { ProjectTemplates } from '../context/project-templates';
import type {
  ProjectTemplateContents,
  SavedProjectTemplate,
} from '../core/template';

function projectTemplatesOptions(
  viewer: string | undefined,
  teamId: string | undefined,
  enabled: boolean
) {
  return {
    queryKey: ['project-templates', viewer, teamId ?? null],
    queryFn: ({
      signal,
      pageParam,
    }: {
      signal: AbortSignal;
      pageParam: string | undefined;
    }) => throwOnErr(() => listProjectTemplates(teamId, signal, pageParam)),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page: ProjectTemplate[], pages: ProjectTemplate[][]) => {
      if (page.length < 100) return undefined;
      const after = page.at(-1)?.id;
      if (
        !after ||
        pages.slice(0, -1).some((previous) => previous.at(-1)?.id === after)
      )
        throw new Error('Project template cursor did not advance');
      return after;
    },
    enabled: Boolean(viewer) && enabled,
    staleTime: 0,
  };
}
/** Account-scoped production queries and commands for the project template editors. */
export function useProjectTemplates(): ProjectTemplates {
  const userId = useUserId();
  const flag = useFeatureFlag(enableProjectTemplates);
  const enabled = () => flag().enabled;
  const cache = useQueryClient();
  const teams = useUserTeamsQuery();
  const team = () => (teams.isSuccess ? teams.data.at(0) : undefined);
  const [needsDefinitions, setNeedsDefinitions] = createSignal(false);
  const definitions = useListPropertiesQuery(
    () => ({ scope: 'all', includeOptions: true }),
    () => enabled() && needsDefinitions()
  );
  const rows = createMemo(() =>
    (definitions.data ?? []).flatMap((item) => {
      const definition = 'definition' in item ? item.definition : item;
      if (
        definition.is_metadata ||
        definition.data_type === 'TAG' ||
        definition.owner.scope === 'database'
      )
        return [];
      return [
        {
          definition,
          options: 'property_options' in item ? item.property_options : [],
        },
      ];
    })
  );
  const domainDefinitions = () =>
    rows().map(({ definition, options }) =>
      toPropertyDefinitionDomain(definition, options)
    );
  const properties = () =>
    rows().map(({ definition, options }) =>
      entityPropertyFromApi({
        definition,
        options,
        value: null,
        property: {
          id: definition.id,
          property_definition_id: definition.id,
          entity_id: '',
          entity_type: 'TASK',
          created_at: definition.created_at,
          updated_at: definition.updated_at,
        },
      })
    );
  const contents = (
    configuration: ProjectTemplateConfiguration
  ): ProjectTemplateContents => ({
    ...templateContents(configuration, domainDefinitions()),
    starterTasks: (configuration.starterTasks ?? []).map((task, index) => ({
      key: String(index),
      contents: templateContents(task.configuration, domainDefinitions()),
      ...(task.taskTemplateId
        ? {
            taskTemplate: {
              id: task.taskTemplateId,
              name: task.configuration.title ?? 'Task template',
            },
          }
        : {}),
      assignee:
        task.assignee.kind === 'person'
          ? { kind: 'person', userId: task.assignee.user_id }
          : task.assignee,
    })),
  });
  const saved = (template: ProjectTemplate): SavedProjectTemplate => ({
    id: template.id,
    name: template.name,
    revision: template.revision,
    teamId: template.teamId ?? null,
    canManage: template.canManage,
    contents: contents(template.configuration),
  });
  const assertCurrent = (
    viewer: string | undefined,
    teamId: string | undefined
  ) => {
    if (!viewer || viewer !== userId() || teamId !== team()?.id || !enabled())
      throw new Error('Project template scope changed');
  };
  return {
    enabled,
    userId,
    team,
    source(open) {
      createEffect(() => {
        if (open()) setNeedsDefinitions(true);
      });
      const query = useInfiniteQuery(() =>
        projectTemplatesOptions(
          userId(),
          team()?.id,
          enabled() && open() && !teams.isPending
        )
      );
      return {
        templates: () => query.data?.pages.flat().map(saved) ?? [],
        loading: () => query.isPending || definitions.isPending,
        error: () =>
          query.isError || definitions.isError || query.isFetchNextPageError,
        hasMore: () => Boolean(query.hasNextPage),
        loadingMore: () => query.isFetchingNextPage,
        async loadMore() {
          if (!open() || !enabled() || query.isFetching || !query.hasNextPage)
            return;
          await query.fetchNextPage();
        },
        async findById(id) {
          const viewer = userId();
          const teamId = team()?.id;
          assertCurrent(viewer, teamId);
          try {
            const template = await throwOnErr(() => getProjectTemplate(id));
            assertCurrent(viewer, teamId);
            return saved(template);
          } catch (error) {
            assertCurrent(viewer, teamId);
            if (thrownResultErrorHasCode(error, 'NOT_FOUND')) return undefined;
            throw error;
          }
        },
        refresh: () =>
          query.isFetchNextPageError ? query.fetchNextPage() : query.refetch(),
      };
    },
    editorSources() {
      setNeedsDefinitions(true);
      const query = useTaskTemplatesQuery({
        viewerId: userId,
        teamId: () => team()?.id,
        enabled,
      });
      return {
        properties,
        loading: () => definitions.isPending,
        templates: {
          items: () =>
            query.isSuccess
              ? query.data.map((item) => ({
                  id: item.id,
                  name: item.name,
                  teamId: item.teamId,
                  contents: templateContents(
                    item.configuration,
                    domainDefinitions()
                  ),
                }))
              : [],
          loading: () => query.isPending,
          error: () => query.isError,
          refresh: () => query.refetch(),
        },
      };
    },
    async save(input) {
      const viewer = userId();
      const teamId = team()?.id;
      assertCurrent(viewer, teamId);
      const id = input.id;
      const revision = input.revision;
      if (id && revision === undefined)
        throw new Error('Missing project template revision');
      const previous = id
        ? await throwOnErr(() => getProjectTemplate(id))
        : undefined;
      assertCurrent(viewer, teamId);
      const configuration: ProjectTemplateConfiguration = {
        ...templateConfiguration(
          input.contents,
          domainDefinitions(),
          previous?.configuration
        ),
        starterTasks: input.contents.starterTasks.map((task) => ({
          configuration: templateConfiguration(
            task.contents,
            domainDefinitions(),
            previous?.configuration.starterTasks?.[Number(task.key)]
              ?.configuration
          ),
          taskTemplateId: task.taskTemplate?.id,
          assignee:
            task.assignee.kind === 'person'
              ? { kind: 'person', user_id: task.assignee.userId }
              : task.assignee,
        })),
      };
      const result = await Telemetry.span('project_template.save', () =>
        throwOnErr(() =>
          id && revision !== undefined
            ? updateProjectTemplate(id, {
                name: input.name,
                revision,
                configuration,
              })
            : createProjectTemplate({
                id: input.creationId,
                name: input.name,
                teamId: input.teamId,
                configuration,
              })
        )
      );
      assertCurrent(viewer, teamId);
      await cache.invalidateQueries({
        queryKey: ['project-templates', viewer],
      });
      return saved(result);
    },
    async remove(template) {
      const viewer = userId();
      const teamId = team()?.id;
      assertCurrent(viewer, teamId);
      await throwOnErr(() =>
        deleteProjectTemplate(template.id, template.revision)
      );
      assertCurrent(viewer, teamId);
      await cache.invalidateQueries({
        queryKey: ['project-templates', viewer],
      });
    },
    async capture(projectId) {
      const viewer = userId();
      const teamId = team()?.id;
      assertCurrent(viewer, teamId);
      setNeedsDefinitions(true);
      await definitions.refetch();
      assertCurrent(viewer, teamId);
      if (definitions.isError)
        throw new Error('Project template fields are unavailable');
      const result = await Telemetry.span('project_template.capture', () =>
        throwOnErr(() =>
          captureProjectTemplate(
            projectId,
            Intl.DateTimeFormat().resolvedOptions().timeZone
          )
        )
      );
      assertCurrent(viewer, teamId);
      return contents(result);
    },
  };
}
