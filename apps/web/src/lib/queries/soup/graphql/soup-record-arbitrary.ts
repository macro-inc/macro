/**
 * Test support: fast-check records for any GraphQL selection, generated from
 * the server schema and the app's documents, so a differential test covers
 * every concrete type and every nullable field a query can return.
 */
import fc from 'fast-check';
import {
  buildSchema,
  type FragmentDefinitionNode,
  type GraphQLCompositeType,
  GraphQLEnumType,
  GraphQLInterfaceType,
  GraphQLList,
  GraphQLNonNull,
  GraphQLObjectType,
  type GraphQLOutputType,
  GraphQLScalarType,
  type GraphQLSchema,
  GraphQLUnionType,
  getNamedType,
  Kind,
  type OperationDefinitionNode,
  parse,
  type SelectionSetNode,
} from 'graphql';
import { match } from 'ts-pattern';
import schemaSource from '../../../../../../../static_assets/schema.graphql?raw';
import clientSchemaSource from '../../../../../graphql-client-schema.graphql?raw';

const schema: GraphQLSchema = buildSchema(
  `${schemaSource}\n${clientSchemaSource}`
);

const definitions = Object.values(
  import.meta.glob(
    '../../../service-clients/service-storage/graphql/*.graphql',
    {
      query: '?raw',
      import: 'default',
      eager: true,
    }
  )
).flatMap((source) => parse(String(source)).definitions);

const fragments = new Map<string, FragmentDefinitionNode>(
  definitions.flatMap((definition) =>
    definition.kind === Kind.FRAGMENT_DEFINITION
      ? [[definition.name.value, definition] as const]
      : []
  )
);

const operations = new Map<string, OperationDefinitionNode>(
  definitions.flatMap((definition) =>
    definition.kind === Kind.OPERATION_DEFINITION && definition.name
      ? [[definition.name.value, definition] as const]
      : []
  )
);

/** Strings mappers branch on, beside arbitrary text. */
const notableStrings = [
  '',
  'Untitled',
  'image/png',
  'text/calendar',
  'application/ics',
  'invite.ics',
  'merged',
  'closed',
  'open',
  'github_pull_request',
  'ATTENDED',
  'user@example.com',
  '2026-11-01T00:00:00Z',
  '1970-01-01T00:00:00Z',
];

const ids = fc.constantFrom('a', 'b', 'c', 'viewer', 'channel-1');
const dateTimes = fc.oneof(
  // A few fixed instants, so timestamp pairs tie.
  fc.constantFrom('2026-11-01T00:00:00.000Z', '2026-11-02T00:00:00.000Z'),
  fc
    .date({
      min: new Date('2020-01-01T00:00:00Z'),
      max: new Date('2030-01-01T00:00:00Z'),
      noInvalidDate: true,
    })
    .map((date) => date.toISOString())
);

function scalar(type: GraphQLScalarType): fc.Arbitrary<unknown> {
  return match<string, fc.Arbitrary<unknown>>(type.name)
    .with('ID', () => ids)
    .with('String', () =>
      fc.oneof(
        { weight: 3, arbitrary: fc.constantFrom(...notableStrings) },
        { weight: 1, arbitrary: fc.string({ maxLength: 8 }) }
      )
    )
    .with('Boolean', () => fc.boolean())
    .with('Int', () => fc.integer({ min: -2, max: 2_000 }))
    .with('Float', () =>
      fc.oneof(fc.constant(0), fc.double({ min: -1, max: 1e6, noNaN: true }))
    )
    .with('DateTime', () => dateTimes)
    .with('SoupCacheProjection', () => fc.constant(null))
    .with('JSON', () => fc.jsonValue({ maxDepth: 2 }))
    .otherwise(() => {
      throw new Error(`No generator for scalar ${type.name}`);
    });
}

function possibleTypes(
  type: GraphQLCompositeType
): readonly GraphQLObjectType[] {
  return type instanceof GraphQLObjectType
    ? [type]
    : schema.getPossibleTypes(type as GraphQLInterfaceType | GraphQLUnionType);
}

function applies(condition: string | undefined, type: GraphQLObjectType) {
  if (!condition || condition === type.name) return true;
  const named = schema.getType(condition);
  return (
    (named instanceof GraphQLInterfaceType ||
      named instanceof GraphQLUnionType) &&
    schema.isSubType(named, type)
  );
}

type Field = { name: string; sets: SelectionSetNode[]; cacheOnly: boolean };

/** Response key -> field name and sub-selections, merged across fragments. */
function collectFields(
  selectionSet: SelectionSetNode,
  type: GraphQLObjectType,
  into = new Map<string, Field>()
) {
  for (const selection of selectionSet.selections) {
    if (selection.kind === Kind.FIELD) {
      const key = selection.alias?.value ?? selection.name.value;
      const entry = into.get(key) ?? {
        name: selection.name.value,
        sets: [],
        cacheOnly: true,
      };
      // A `@cacheOnly` field is left out of the results callers see.
      entry.cacheOnly &&= Boolean(
        selection.directives?.some(
          (directive) => directive.name.value === 'cacheOnly'
        )
      );
      if (selection.selectionSet) entry.sets.push(selection.selectionSet);
      into.set(key, entry);
    } else if (selection.kind === Kind.INLINE_FRAGMENT) {
      if (applies(selection.typeCondition?.name.value, type))
        collectFields(selection.selectionSet, type, into);
    } else {
      const fragment = fragments.get(selection.name.value);
      if (!fragment)
        throw new Error(`Unknown fragment ${selection.name.value}`);
      if (applies(fragment.typeCondition.name.value, type))
        collectFields(fragment.selectionSet, type, into);
    }
  }
  return into;
}

function value(
  type: GraphQLOutputType,
  sets: SelectionSetNode[],
  depth: number,
  nullable = true
): fc.Arbitrary<unknown> {
  if (type instanceof GraphQLNonNull)
    return value(type.ofType, sets, depth, false);
  const inner = (): fc.Arbitrary<unknown> => {
    if (type instanceof GraphQLList)
      return fc.array(value(type.ofType, sets, depth + 1), {
        maxLength: depth > 3 ? 0 : 3,
      });
    if (type instanceof GraphQLScalarType) return scalar(type);
    if (type instanceof GraphQLEnumType)
      return fc.oneof(
        {
          weight: 9,
          arbitrary: fc.constantFrom(
            ...type.getValues().map((entry) => entry.value)
          ),
        },
        // A value a newer server may send that this build does not know.
        { weight: 1, arbitrary: fc.constant('UNKNOWN_TO_THIS_BUILD') }
      );
    return fc.oneof(
      ...possibleTypes(type as GraphQLCompositeType).map((concrete) =>
        object(concrete, sets, depth + 1)
      )
    );
  };
  return nullable ? fc.option(inner(), { nil: null, freq: 4 }) : inner();
}

function object(
  type: GraphQLObjectType,
  sets: SelectionSetNode[],
  depth: number
): fc.Arbitrary<Record<string, unknown>> {
  const fields = new Map<string, Field>();
  const omissible: string[] = [];
  for (const set of sets) collectFields(set, type, fields);
  const shape: Record<string, fc.Arbitrary<unknown>> = {};
  for (const [key, { name, sets: childSets, cacheOnly }] of fields) {
    if (cacheOnly) omissible.push(key);
    if (name === '__typename') {
      shape[key] = fc.constant(type.name);
      continue;
    }
    const field = type.getFields()[name];
    if (!field) throw new Error(`${type.name} has no field ${name}`);
    shape[key] = value(field.type, childSets, depth);
  }
  return fc.record(shape, {
    requiredKeys: Object.keys(shape).filter((key) => !omissible.includes(key)),
  });
}

/**
 * Records a selection of `fragmentName` returns, one arbitrary per concrete
 * type the fragment's type condition allows, keyed by type name.
 */
export function fragmentRecordArbitraries(
  fragmentName: string
): Map<string, fc.Arbitrary<Record<string, unknown>>> {
  const fragment = fragments.get(fragmentName);
  if (!fragment) throw new Error(`Unknown fragment ${fragmentName}`);
  const condition = schema.getType(fragment.typeCondition.name.value);
  return new Map(
    possibleTypes(condition as GraphQLCompositeType).map((type) => [
      type.name,
      object(type, [fragment.selectionSet], 0),
    ])
  );
}

/** The selections under `path` (response keys) in `selectionSet`. */
function selectionsAt(
  selectionSet: SelectionSetNode,
  path: readonly string[]
): SelectionSetNode[] {
  const [key, ...rest] = path;
  if (key === undefined) return [selectionSet];
  return selectionSet.selections.flatMap((selection) =>
    selection.kind === Kind.FIELD &&
    (selection.alias?.value ?? selection.name.value) === key &&
    selection.selectionSet
      ? selectionsAt(selection.selectionSet, rest)
      : []
  );
}

/**
 * Records the `user.soup.items` selection of the operation `operationName`
 * returns, one arbitrary per concrete Soup item type, keyed by type name.
 */
export function soupItemRecordArbitraries(
  operationName: string
): Map<string, fc.Arbitrary<Record<string, unknown>>> {
  const operation = operations.get(operationName);
  if (!operation) throw new Error(`Unknown operation ${operationName}`);
  const sets = selectionsAt(operation.selectionSet, ['user', 'soup', 'items']);
  if (sets.length === 0)
    throw new Error(`${operationName} selects no Soup items`);
  const user = schema.getQueryType()?.getFields().user;
  const soup = user && (getNamedType(user.type) as GraphQLObjectType);
  const items = soup?.getFields().soup;
  const page = items && (getNamedType(items.type) as GraphQLObjectType);
  const item = page?.getFields().items;
  if (!item) throw new Error('The schema has no Soup items field');
  const itemType = getNamedType(item.type) as GraphQLCompositeType;
  return new Map(
    possibleTypes(itemType).map((type) => [type.name, object(type, sets, 0)])
  );
}
