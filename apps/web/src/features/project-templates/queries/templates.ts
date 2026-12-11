import { useFeatureFlag } from '@app/lib/analytics/posthog';
import { enableProjectTemplates } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { entityPropertyFromApi } from '@property/api/converters';
import type { PropertyDefinitionDomain } from '@property/types';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { queryReadyGate } from '@queries/gate';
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
import {
  type InfiniteData,
  useInfiniteQuery,
  useIsMutating,
  useMutation,
  useQueryClient,
} from '@tanstack/solid-query';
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

type ProjectTemplatePage = { items: ProjectTemplate[]; next?: string };
type ProjectTemplateDelete = {
  viewer: string;
  teamId?: string;
  template: SavedProjectTemplate;
};
function projectTemplatesOptions(
  viewer: string | undefined,
  teamId: string | undefined,
  enabled: boolean
) {
  return {
    queryKey: ['project-templates', viewer, teamId ?? null, 'cursor-pages'],
    queryFn: async ({
      signal,
      pageParam,
    }: {
      signal: AbortSignal;
      pageParam: string | undefined;
    }): Promise<ProjectTemplatePage> => {
      const items = await throwOnErr(() =>
        listProjectTemplates(teamId, signal, pageParam)
      );
      const next = items.length === 100 ? items.at(-1)?.id : undefined;
      if (next && next === pageParam)
        throw new Error('Project template cursor did not advance');
      return { items, next };
    },
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (
      page: ProjectTemplatePage,
      pages: ProjectTemplatePage[]
    ) => {
      if (
        page.next &&
        pages.slice(0, -1).some((previous) => previous.next === page.next)
      )
        throw new Error('Project template cursor did not advance');
      return page.next;
    },
    enabled: Boolean(viewer) && enabled,
    staleTime: 0,
  };
}

/** Builds detached template contents from query data, which is a Solid store. */
export function projectTemplateContents(
  configuration: ProjectTemplateConfiguration,
  definitions: readonly PropertyDefinitionDomain[]
): ProjectTemplateContents {
  return {
    ...templateContents(configuration, definitions),
    starterTasks: (configuration.starterTasks ?? []).map((task, index) => ({
      key: String(index),
      contents: templateContents(task.configuration, definitions),
      ...(task.taskTemplateId
        ? {
            taskTemplate: {
              id: task.taskTemplateId,
              name: task.configuration.title ?? 'Task template',
            },
          }
        : {}),
      // Copy rather than pass the store object on: drafts structuredClone it.
      assignee:
        task.assignee.kind === 'person'
          ? { kind: 'person', userId: task.assignee.user_id }
          : { kind: task.assignee.kind },
    })),
  };
}

/** Account-scoped production queries and commands for the project template editors. */
export function useProjectTemplates(): ProjectTemplates {
  const userId = useUserId();
  const flag = useFeatureFlag(enableProjectTemplates);
  const enabled = () => flag().enabled;
  const cache = useQueryClient();
  const removing = useIsMutating(() => ({
    mutationKey: ['project-template-delete', userId()],
  }));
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
  const contents = (configuration: ProjectTemplateConfiguration) =>
    projectTemplateContents(configuration, domainDefinitions());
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
  const deleteMutation = useMutation(() => ({
    mutationKey: ['project-template-delete', userId()],
    mutationFn: async (input: ProjectTemplateDelete) => {
      assertCurrent(input.viewer, input.teamId);
      await Telemetry.span('project_template.delete', () =>
        throwOnErr(() =>
          deleteProjectTemplate(input.template.id, input.template.revision)
        )
      );
      assertCurrent(input.viewer, input.teamId);
    },
    onMutate: async (input: ProjectTemplateDelete) => {
      assertCurrent(input.viewer, input.teamId);
      const filter = {
        queryKey: ['project-templates', input.viewer],
        predicate: (query: { queryKey: readonly unknown[] }) =>
          query.queryKey[3] === 'cursor-pages',
      };
      await cache.cancelQueries(filter);
      assertCurrent(input.viewer, input.teamId);
      const previous =
        cache.getQueriesData<InfiniteData<ProjectTemplatePage>>(filter);
      cache.setQueriesData<InfiniteData<ProjectTemplatePage>>(filter, (data) =>
        data
          ? {
              ...data,
              pages: data.pages.map((page) => ({
                ...page,
                items: page.items.filter(
                  (item) => item.id !== input.template.id
                ),
              })),
            }
          : data
      );
      return previous;
    },
    onError: (_error, input, previous) => {
      if (userId() !== input.viewer || team()?.id !== input.teamId) return;
      for (const [key, data] of previous ?? []) {
        if (!data) continue;
        cache.setQueryData<InfiniteData<ProjectTemplatePage>>(
          key,
          (current) => {
            if (
              !current ||
              current.pages.some((page) =>
                page.items.some((item) => item.id === input.template.id)
              )
            )
              return current;
            return {
              ...current,
              pages: current.pages.map((page, pageIndex) => {
                const index =
                  data.pages[pageIndex]?.items.findIndex(
                    (item) => item.id === input.template.id
                  ) ?? -1;
                const deleted = data.pages[pageIndex]?.items[index];
                if (!deleted) return page;
                const items = [...page.items];
                items.splice(index, 0, deleted);
                return { ...page, items };
              }),
            };
          }
        );
      }
    },
    onSettled: (_data, _error, input) => {
      if (
        cache.isMutating({
          mutationKey: ['project-template-delete', input.viewer],
        }) === 1
      )
        fireAndForget(
          cache.invalidateQueries({
            queryKey: ['project-templates', input.viewer],
          }),
          'project-templates'
        );
    },
  }));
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
          enabled() && open() && !teams.isPending && removing() === 0
        )
      );
      return {
        templates: () =>
          queryReadyGate(query)
            ? query.data.pages.flatMap((page) => page.items).map(saved)
            : [],
        loading: () => query.isPending || definitions.isPending,
        error: () =>
          query.isError || definitions.isError || query.isFetchNextPageError,
        hasMore: () => Boolean(query.hasNextPage),
        loadingMore: () => query.isFetchingNextPage,
        async loadMore() {
          if (
            !open() ||
            !enabled() ||
            removing() > 0 ||
            query.isFetching ||
            !query.hasNextPage
          )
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
        async refresh() {
          if (removing() > 0) return;
          return query.isFetchNextPageError
            ? query.fetchNextPage()
            : query.refetch();
        },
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
      if (!viewer) return;
      await deleteMutation.mutateAsync({ viewer, teamId, template });
    },
    async capture(projectId) {
      const viewer = userId();
      const teamId = team()?.id;
      assertCurrent(viewer, teamId);
      setNeedsDefinitions(true);

      // The field catalog and the captured project are independent reads:
      // wait for both together rather than one round trip after the other.
      const [, result] = await Promise.all([
        definitions.refetch(),
        Telemetry.span('project_template.capture', () =>
          throwOnErr(() =>
            captureProjectTemplate(
              projectId,
              Intl.DateTimeFormat().resolvedOptions().timeZone
            )
          )
        ),
      ]);
      assertCurrent(viewer, teamId);
      if (definitions.isError)
        throw new Error('Project template fields are unavailable');
      return contents(result);
    },
  };
}
