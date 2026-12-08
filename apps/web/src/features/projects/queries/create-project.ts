import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import type { CacheHost } from '@graphql-cache/host/types';
import { Telemetry } from '@macro-inc/observability';
import { propertyValueToApi } from '@property/api/converters';
import { toGraphqlSetPropertyValue } from '@queries/properties/graphql/entity';
import { refetchSoupEntity } from '@queries/soup/cache';
import { refreshActiveGraphqlFoldersQueries } from '@queries/storage/graphql-folders';
import type { CreateInitiativeInput } from '@service-storage/graphql/generated/graphql';
import type {
  initiativeClient,
  mapInitiativeDetail,
} from '@service-storage/initiative';
import { type QueryClient, useMutation } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import type { ProjectCreationInput } from '../context/projects-context';
import { captureProjectCacheScope } from './project-cache-scope';
import { seedProjectDetail } from './project-identity';
import { toProjectDetail } from './project-model';

/** The drafted values travel with the create, as a task's do. */
export function createInitiativeInput(
  input: ProjectCreationInput
): CreateInitiativeInput {
  const properties = input.properties.flatMap(({ property, value }) => {
    const graphqlValue = toGraphqlSetPropertyValue(
      propertyValueToApi(value, property.isMultiSelect)
    );
    // An unset value is already the server's default.
    return graphqlValue
      ? [
          {
            propertyDefinitionId: property.propertyDefinitionId,
            value: graphqlValue,
          },
        ]
      : [];
  });
  const tags = (input.tags ?? []).flatMap(
    ({ propertyDefinitionId, optionIds }) =>
      optionIds.length
        ? [
            {
              propertyDefinitionId,
              value: { multiSelectOption: [...optionIds] },
            },
          ]
        : []
  );
  return {
    name: input.name,
    description: input.description.trim() || undefined,
    shareWithTeam: input.shareWithTeam,
    ...(input.parentFolderId ? { parentFolderId: input.parentFolderId } : {}),
    propertyValues: [...properties, ...tags],
  };
}

/**
 * One request creates the project with its values. Like task creation, it
 * resolves as soon as the server answers: the response seeds the project's
 * detail, and the lists catch up in the background.
 */
export function createProjectMutation(
  client: Pick<typeof initiativeClient, 'create'>,
  cache: QueryClient,
  userId: Accessor<string | undefined>,
  cacheHost: () => CacheHost | undefined = () => undefined,
  createFromTemplate?: (
    input: ProjectCreationInput
  ) => Promise<ReturnType<typeof mapInitiativeDetail>>
) {
  return useMutation(
    () => ({
      mutationFn: (input: ProjectCreationInput) =>
        Telemetry.span('project.create', async (span) => {
          span.setAttr('project.property_count', input.properties.length);
          span.setAttr('project.share_with_team', input.shareWithTeam);
          const scope = captureProjectCacheScope(userId, cacheHost);
          try {
            const project =
              input.templateApplication && createFromTemplate
                ? await createFromTemplate(input)
                : await throwOnErr(() =>
                    client.create(createInitiativeInput(input))
                  );
            span.setAttr('project.id', project.id);
            if (scope.isCurrent()) {
              await seedProjectDetail(
                scope.viewer,
                project,
                scope.generation,
                scope.host
              );
              if (scope.isCurrent()) {
                fireAndForget(
                  refetchSoupEntity(project.id, 'initiative', {
                    ownTouch: true,
                    refreshGraphql: true,
                  }),
                  'projects'
                );
                fireAndForget(refreshActiveGraphqlFoldersQueries(), 'projects');
              }
            }
            return toProjectDetail(project);
          } finally {
            scope.dispose();
          }
        }),
    }),
    () => cache
  );
}
