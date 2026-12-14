import type { SoupPropertyWithOptions } from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { isCompletedStatus, selectedOption } from '@property/utils/task-status';
import type { SoupSelectedOption } from '@service-storage/generated/schemas';
import type {
  SoupAgentSessionFieldsFragment,
  SoupPropertyFieldsFragment,
  TaskDependencyStateFieldsFragment,
} from '@service-storage/graphql/generated/graphql';
import type { GraphqlSoupItem } from '@service-storage/graphql-soup';
import { match } from 'ts-pattern';

type GraphqlSoupEntity = GraphqlSoupItem;
type GraphqlProperty = Extract<
  GraphqlSoupEntity,
  { __typename: 'GraphqlSoupDocument' }
>['properties'][number];
type GraphqlPropertyValue = NonNullable<GraphqlProperty['value']>;
type GraphqlSoupDocument = Extract<
  GraphqlSoupEntity,
  { __typename: 'GraphqlSoupDocument' }
>;

function mapGraphqlPropertyValue(
  value: GraphqlPropertyValue | null | undefined
) {
  if (!value) return value;

  return match(value)
    .with({ __typename: 'GraphqlBooleanPropertyValue' }, ({ boolValue }) => ({
      type: 'Boolean' as const,
      value: boolValue,
    }))
    .with({ __typename: 'GraphqlNumberPropertyValue' }, ({ numberValue }) => ({
      type: 'Number' as const,
      value: numberValue,
    }))
    .with({ __typename: 'GraphqlStringPropertyValue' }, ({ stringValue }) => ({
      type: 'String' as const,
      value: stringValue,
    }))
    .with(
      { __typename: 'GraphqlDatePropertyValue' },
      ({ dateValue, dateHasTime }) => ({
        type: 'Date' as const,
        value: dateValue,
        ...(dateHasTime ? { has_time: true } : {}),
      })
    )
    .with(
      { __typename: 'GraphqlDateRangePropertyValue' },
      ({ rangeStart, rangeEnd }) => ({
        type: 'DateRange' as const,
        value: { start: rangeStart, end: rangeEnd },
      })
    )
    .with(
      { __typename: 'GraphqlSelectOptionPropertyValue' },
      ({ optionIds }) => ({
        type: 'SelectOption' as const,
        value: optionIds,
      })
    )
    .with(
      { __typename: 'GraphqlEntityReferencePropertyValue' },
      ({ references }) => ({
        type: 'EntityReference' as const,
        value: references.map((reference) => ({
          entity_id: reference.entityId,
          entity_type: reference.entityType,
          specific_message_id: reference.specificMessageId ?? undefined,
        })),
      })
    )
    .with({ __typename: 'GraphqlLinkPropertyValue' }, ({ urls }) => ({
      type: 'Link' as const,
      value: urls,
    }))
    .exhaustive(() => null);
}

/** The options the server described with a select value. */
export function mapSelectedOptions(
  value: GraphqlPropertyValue | null | undefined
): SoupSelectedOption[] | undefined {
  if (value?.__typename !== 'GraphqlSelectOptionPropertyValue') return;
  return value.selectedOptions?.map((option) => ({
    id: option.id,
    group: option.group,
    source_option_id: option.sourceOptionId,
    display_order: option.displayOrder,
    color: option.color,
  }));
}

/** Maps GraphQL property fragments to the shared Soup property shape. */
export function mapGraphqlProperties(
  properties: SoupPropertyFieldsFragment[],
  taskProperties?: SoupPropertyFieldsFragment[]
): SoupPropertyWithOptions[] {
  const overrides = new Set(
    taskProperties?.map((property) => property.propertyDefinitionId)
  );
  const merged = [
    ...properties.filter(
      (property) => !overrides.has(property.propertyDefinitionId)
    ),
    ...(taskProperties ?? []),
  ];
  return merged.map((property) => {
    const selected = mapSelectedOptions(property.value);
    return {
      id: property.id,
      definition: {
        id: property.propertyDefinitionId,
        display_name: property.displayName,
        data_type: property.dataType,
        is_multi_select: property.isMultiSelect,
        specific_entity_type: property.specificEntityType ?? null,
        is_system: property.isSystem,
        is_metadata: property.isMetadata,
        owner: { scope: 'system' as const },
        created_at: '',
        updated_at: '',
      },
      value: mapGraphqlPropertyValue(property.value),
      ...(selected ? { selected_options: selected } : {}),
    };
  });
}

export function mapDocumentSubType(
  subType: GraphqlSoupDocument['subType'],
  taskState?: TaskDependencyStateFieldsFragment | null
) {
  if (!subType) return undefined;
  return match(subType)
    .with({ __typename: 'GraphqlTaskSubType' }, ({ isCompleted }) => {
      if (!taskState)
        return { type: 'task' as const, is_completed: isCompleted };
      const status = taskState.properties.find(
        (property) =>
          property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.STATUS
      )?.value;
      return {
        type: 'task' as const,
        is_completed:
          status?.__typename === 'GraphqlSelectOptionPropertyValue' &&
          status.optionIds.some((id) =>
            isCompletedStatus(selectedOption(mapSelectedOptions(status), id))
          ),
      };
    })
    .with({ __typename: 'GraphqlSnippetSubType' }, () => ({
      type: 'snippet' as const,
    }))
    .with({ __typename: 'GraphqlSkillSubType' }, () => ({
      type: 'skill' as const,
    }))
    .with({ __typename: 'GraphqlInitiativeDescriptionSubType' }, () => ({
      type: 'initiative_description' as const,
    }))
    .exhaustive(() => undefined);
}

/**
 * A channel's type as entities spell it. The server sends one of the four
 * below; a type this client does not know reads as a public channel.
 */
export function normalizeChannelType(
  channelType: string
): 'direct_message' | 'private' | 'public' | 'team' {
  return match(channelType.toLowerCase())
    .with('direct_message', () => 'direct_message' as const)
    .with('private', () => 'private' as const)
    .with('team', () => 'team' as const)
    .otherwise(() => 'public' as const);
}

/** An agent session's own row fields in the REST shape, without the
 * notifications a list selects alongside them. */
export function mapGraphqlAgentSessionRow(
  entity: SoupAgentSessionFieldsFragment & { id: string }
) {
  return {
    id: entity.id,
    name: entity.sessionName,
    archivedBy: match(entity.archivedBy)
      .with('USER', () => 'user' as const)
      .with('PULL_REQUEST_MERGED', () => 'pull_request_merged' as const)
      .with('RUNTIME_CLOSED', () => 'runtime_closed' as const)
      .with(null, () => null)
      // A cause this build does not know still archived the session.
      .exhaustive(() => 'user' as const),
    archivedAt: entity.archivedAt,
    ownerId: entity.ownerId,
    botId: entity.botId,
    harness: entity.harness,
    repoUrl: entity.repoUrl,
    repoBranch: entity.repoBranch,
    pullRequestUrl: entity.pullRequestUrl,
    workingBranch: entity.workingBranch,
    pullRequestState: match(entity.pullRequestState)
      .with('OPEN', () => 'open' as const)
      .with('DRAFT', () => 'draft' as const)
      .with('CLOSED', () => 'closed' as const)
      .with('MERGED', () => 'merged' as const)
      .with(null, () => null)
      .exhaustive(() => null),
    pullRequestId: entity.pullRequestId,
    turnState: entity.turnState,
    bot: entity.bot,
    threadId: entity.threadId,
    source: match(entity.source)
      .with('USER', () => 'user' as const)
      .with('AGENT', () => 'agent' as const)
      .with('ROUTINE', () => 'routine' as const)
      .exhaustive(() => 'user' as const),
    visibility: match(entity.visibility)
      .with('LISTED', () => 'listed' as const)
      .with('UNLISTED', () => 'unlisted' as const)
      .with('HIDDEN', () => 'hidden' as const)
      .exhaustive(() => 'listed' as const),
    status: entity.status,
    createdAt: entity.createdAt,
    updatedAt: entity.updatedAt,
    viewedAt: entity.viewedAt,
    properties: mapGraphqlProperties(entity.properties),
  };
}
