import { createTaskWithProperties } from '@block-md/util/taskComposerProperties';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import type { CacheHost } from '@graphql-cache/host/types';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { useListPropertiesQuery } from '@queries/properties/definitions';
import {
  createGraphqlBulkSaveEntityPropertiesMutation,
  refetchGraphqlInitiativeProperties,
} from '@queries/properties/graphql/entity';
import { propertiesKeys } from '@queries/properties/keys';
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
            await refresh(ids);
            // Search reads an index that catches up asynchronously, so its
            // refetch can still return the deleted projects.
            const failed = new Set(failures.map(({ id }) => id));
            removeSearchEntities(
              new Set(ids.filter((id) => !failed.has(id))),
              (item) => item.type === 'project'
            );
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
          const [failure] = await remove.mutateAsync([id]);
          if (failure) throw failure.error;
        },
        deleteMany: async (ids) =>
          (await remove.mutateAsync(ids)).map(({ id }) => id),
        saveProperty: (id, property, value) =>
          saveProperties([{ id, property, value }]),
        saveProperties,
        assignTasks: (projectId, taskIds) =>
          assign.mutateAsync({ projectId, taskIds }),
      };
    },
  };
  return context;
}
