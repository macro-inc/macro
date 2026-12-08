import { createTaskWithProperties } from '@block-md/util/taskComposerProperties';
import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { withinBudget } from '@core/util/within-budget';
import type { CacheHost } from '@graphql-cache/host/types';
import { Telemetry } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import {
  createGraphqlBulkSaveEntityPropertiesMutation,
  refetchGraphqlInitiativeProperties,
} from '@queries/properties/graphql/entity';
import { propertiesKeys } from '@queries/properties/keys';
import { reportPropertySaveFailure } from '@queries/properties/save-refusal';
import { removeSearchEntities } from '@queries/soup/cache';
import { soupKeys } from '@queries/soup/keys';
import type { initiativeClient } from '@service-storage/initiative';
import { type QueryClient, useMutation } from '@tanstack/solid-query';
import { type Client, CombinedError } from '@urql/core';
import type { Accessor } from 'solid-js';
import type { ProjectsContext } from '../context/projects-context';
import { assignProjectTasks } from '../core/assignment';
import { createProjectMutation } from './create-project';
import {
  createProjectDetailQuery,
  createProjectIdentityQuery,
} from './project-identity';
import { projectDefinitionProperties } from './project-properties';
import { refreshProjectQueries } from './project-revalidation';
import { createProjectSoupSource } from './project-soup';
import { TASK_PROJECT_PROPERTY, taskProjectValue } from './task-project';

type ProjectCommands = ReturnType<ProjectsContext['createCommands']>;

const accessLost = (error: unknown) =>
  ['UNAUTHORIZED', 'FORBIDDEN', 'NOT_FOUND'].some(
    (code) =>
      thrownResultErrorHasCode(error, code) ||
      (error instanceof CombinedError &&
        error.graphQLErrors.some((error) => error.extensions.code === code))
  );

const CACHE_DROP_BUDGET_MS = 1000;

type CacheDropOutcome = 'dropped' | 'failed' | 'late' | 'opening' | 'no_cache';

async function dropOutcome(
  dropping: Promise<unknown>
): Promise<CacheDropOutcome> {
  const [settled] = await Promise.allSettled([dropping]);
  return settled.status === 'fulfilled' ? 'dropped' : 'failed';
}

/** GraphQL Soup lists projects. */
export type ProjectSoupTransport = {
  client(): Client;
  cacheHost?(): CacheHost | undefined;
  /** The zone lists compare whole days in; none while whole days are off. */
  wholeDayZone?(): string | undefined;
};

/** Transport and cache mechanics stay outside the feature's reactive consumers. */
export function createProjectSources(
  client: typeof initiativeClient,
  soup: ProjectSoupTransport,
  cache: QueryClient,
  userId: Accessor<string | undefined>,
  createReadGate: () => Accessor<boolean> = () => () => true,
  createFromTemplate?: Parameters<typeof createProjectMutation>[4]
): ProjectsContext {
  const refresh = (projectIds: Iterable<string> | null) =>
    refreshProjectQueries(
      projectIds,
      soup.client(),
      cache,
      soup.cacheHost ?? (() => undefined)
    );
  const context: ProjectsContext = {
    userId,
    createPropertyDefinitionsSource() {
      const definitions = useListPropertiesQuery(() => ({
        scope: 'system',
        includeOptions: true,
      }));
      return {
        loading: () => definitions.isPending,
        error: () => definitions.error ?? undefined,
        properties: () =>
          definitions.isPending
            ? []
            : projectDefinitionProperties(definitions.data ?? []),
      };
    },
    createCollectionSource(filters = () => ({}), enabled = () => true) {
      const readEnabled = createReadGate();
      return createProjectSoupSource(
        soup.client,
        filters,
        () => Boolean(userId()) && readEnabled() && enabled(),
        () => soup.wholeDayZone?.()
      );
    },
    createProjectSource(id) {
      const readEnabled = createReadGate();
      const query = createProjectDetailQuery(
        soup.client,
        userId,
        id,
        readEnabled
      );
      return {
        project: () =>
          !readEnabled() || query.isPending || accessLost(query.error)
            ? undefined
            : query.data?.project,
        properties: () =>
          !readEnabled() || query.isPending || accessLost(query.error)
            ? []
            : (query.data?.properties ?? []),
        loading: () => readEnabled() && query.isPending,
        error: () => (readEnabled() ? (query.error ?? undefined) : undefined),
        refresh: async () => {
          if (!readEnabled()) return;
          await refresh([id()]);
        },
      };
    },
    createProjectIdentitySource(id) {
      const readEnabled = createReadGate();
      const query = createProjectIdentityQuery(
        soup.client,
        userId,
        id,
        readEnabled
      );
      return {
        project: () =>
          !readEnabled() || query.isPending || accessLost(query.error)
            ? undefined
            : query.data,
      };
    },
    createCommands() {
      // A task joins a project through its Project property, set at creation.
      // The composer starts in the project, so keep a changed or cleared value.
      const createTask: ProjectCommands['createTask'] = (
        projectId,
        title,
        content,
        properties,
        ...rest
      ) =>
        createTaskWithProperties(
          title,
          content,
          properties.some(([id]) => id === SYSTEM_PROPERTY_IDS.PROJECT)
            ? properties
            : [
                ...properties,
                [SYSTEM_PROPERTY_IDS.PROJECT, taskProjectValue(projectId)],
              ],
          ...rest
        );
      const create = createProjectMutation(
        client,
        cache,
        userId,
        soup.cacheHost,
        createFromTemplate
      );
      const update = useMutation(
        () => ({
          mutationFn: ({
            id,
            ...body
          }: {
            id: string;
            name?: string;
            memberIds?: string[];
            parentFolderId?: string | null;
          }) => throwOnErr(() => client.update(id, body)),
          onSuccess: (_result, { id }) => refresh([id]),
        }),
        () => cache
      );
      const dropFromSearch = (deleted: Set<string>) =>
        removeSearchEntities(deleted, (item) => item.type === 'project');
      const settleDeletes = async (
        ids: readonly string[],
        deleted: Set<string>
      ) => {
        await refresh(ids);
        // Search reads an index that catches up asynchronously, so its
        // refetch can still return the deleted projects.
        dropFromSearch(deleted);
      };
      // Deletes resolve with their failures so a batch refreshes the list once.
      const remove = useMutation(
        () => ({
          mutationFn: async (ids: readonly string[]) => {
            const failures: { id: string; error: unknown }[] = [];
            await Promise.all(
              ids.map(async (id) => {
                try {
                  await throwOnErr(() => client.delete(id));
                } catch (error) {
                  failures.push({ id, error });
                }
              })
            );
            return failures;
          },
          onSuccess: async (failures, ids) => {
            if (failures.length === ids.length) return;
            const failed = new Set(failures.map(({ id }) => id));
            await settleDeletes(
              ids,
              new Set(ids.filter((id) => !failed.has(id)))
            );
          },
        }),
        () => cache
      );
      // An engine still opening holds the write until it opens, and a busy or
      // stuck one has no deadline for it, so the delete waits for the drop
      // only briefly and only on an open engine; the drop goes on behind it.
      const dropFromCache = async (id: string): Promise<CacheDropOutcome> => {
        const host = soup.cacheHost?.();
        if (!host || host.disabled) return 'no_cache';
        const opening = host.isReady?.() === false;
        const dropping = host.deleteRecords([`GraphqlSoupInitiative:${id}`]);
        fireAndForget(dropping, 'projects');
        if (opening) return 'opening';
        return (
          (await withinBudget(dropOutcome(dropping), CACHE_DROP_BUDGET_MS)) ??
          'late'
        );
      };
      // A project's page answers its own delete when the server does, as a
      // document's page does, so it toasts and leaves without waiting for the
      // refresh, which can take seconds. Search and the cache drop the project
      // at once too: the server's cache deletion reaches this tab after the
      // page has left, and the Projects list it leaves to would show the
      // project from its cached page until its own read lands.
      const removeOne = useMutation(
        () => ({
          mutationFn: (id: string) =>
            Telemetry.span('project.delete', async (span) => {
              span.setAttr('project.id', id);
              await throwOnErr(async () => {
                const deleted = await client.delete(id);
                if (deleted.isErr()) span.error('Project delete failed');
                return deleted;
              });
              await span.run(() =>
                Telemetry.span('project.delete.cache_drop', async (drop) => {
                  const outcome = await dropFromCache(id);
                  drop.setAttr('project.cache_drop.outcome', outcome);
                  if (outcome === 'failed')
                    drop.error('Project cache drop failed');
                })
              );
            }),
          onSuccess: (_result, id) => {
            dropFromSearch(new Set([id]));
            fireAndForget(settleDeletes([id], new Set([id])), 'projects');
          },
        }),
        () => cache
      );
      const property = createGraphqlBulkSaveEntityPropertiesMutation({
        onSuccess: async (input) => {
          await Promise.all([
            refresh(input.properties.map(({ entityId }) => entityId)),
            ...[
              ...new Set(input.properties.map(({ entityId }) => entityId)),
            ].map(refetchGraphqlInitiativeProperties),
            ...input.properties.map(({ entityId }) =>
              cache.invalidateQueries({
                queryKey: propertiesKeys.entity({
                  entityType: 'INITIATIVE',
                  entityId,
                }).queryKey,
              })
            ),
          ]);
        },
      });
      const taskProject = createGraphqlBulkSaveEntityPropertiesMutation();
      const assign = useMutation(
        () => ({
          mutationFn: ({
            projectId,
            taskIds,
          }: {
            projectId?: string;
            taskIds: readonly string[];
          }) =>
            assignProjectTasks(
              async (taskId, projectId) => {
                const result = await taskProject.mutateAsync({
                  properties: [
                    {
                      entityType: 'TASK',
                      entityId: taskId,
                      property: TASK_PROJECT_PROPERTY,
                      apiValues: taskProjectValue(projectId),
                    },
                  ],
                });
                if (result.error) throw result.error;
              },
              projectId,
              taskIds
            ),
          onSettled: async (_results, _error, { projectId, taskIds }) => {
            await Promise.all([
              // Clearing tasks' project cannot name the projects they leave.
              refresh(projectId ? [projectId] : null),
              cache.invalidateQueries({ queryKey: soupKeys._def }),
              ...taskIds.map((entityId) =>
                cache.invalidateQueries({
                  queryKey: propertiesKeys.entity({
                    entityType: 'TASK',
                    entityId,
                  }).queryKey,
                })
              ),
            ]);
          },
        }),
        () => cache
      );
      const saveProperties: ProjectCommands['saveProperties'] = async (
        updates
      ) => {
        const result = await property.mutateAsync({
          properties: updates.map(({ id, property, value }) => ({
            entityType: 'INITIATIVE',
            entityId: id,
            property,
            apiValues: value,
          })),
        });
        if (result.error) throw result.error;
      };
      return {
        createTask,
        pending: () =>
          create.isPending ||
          update.isPending ||
          remove.isPending ||
          removeOne.isPending ||
          property.isPending ||
          assign.isPending,
        create: (input) => create.mutateAsync(input),
        rename: async (id, name) => {
          await update.mutateAsync({ id, name });
        },
        setMembers: async (id, memberIds) => {
          await update.mutateAsync({ id, memberIds });
        },
        moveToFolder: async (id, parentFolderId) => {
          await update.mutateAsync({ id, parentFolderId });
        },
        ensureFolder: async (id) => {
          const folderId = await throwOnErr(() => client.ensureFolder(id));
          await refresh([id]);
          return folderId;
        },
        delete: async (id) => {
          await removeOne.mutateAsync(id);
        },
        deleteMany: async (ids) =>
          (await remove.mutateAsync(ids)).map(({ id }) => id),
        // One value set from a pill, the Properties panel or a list cell:
        // a failure says why, in the server's words when it refused the
        // write (a project can have one agent). Bulk menus word their own.
        saveProperty: async (id, property, value) => {
          try {
            await saveProperties([{ id, property, value }]);
          } catch (error) {
            reportPropertySaveFailure(
              error instanceof Error ? error : new Error(String(error))
            );
            throw error;
          }
        },
        saveProperties,
        assignTasks: (projectId, taskIds) =>
          assign.mutateAsync({ projectId, taskIds }),
      };
    },
  };
  return context;
}
