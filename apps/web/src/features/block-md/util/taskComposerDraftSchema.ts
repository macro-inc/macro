import { isBotPrincipalId } from '@core/constant/macroAgent';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityType } from '@service-properties/generated/schemas/entityType';
import { z } from 'zod';

const propertyValue = z.discriminatedUnion('valueType', [
  z.object({ valueType: z.literal('STRING'), value: z.string().nullable() }),
  z.object({ valueType: z.literal('NUMBER'), value: z.number().nullable() }),
  z.object({ valueType: z.literal('BOOLEAN'), value: z.boolean().nullable() }),
  z.object({
    valueType: z.literal('DATE'),
    value: z.iso
      .datetime()
      .transform((value) => new Date(value))
      .nullable(),
  }),
  z.object({
    valueType: z.literal('DATE_RANGE'),
    value: z
      .object({
        allDay: z.boolean(),
        start: z.iso.datetime().transform((value) => new Date(value)),
        end: z.iso.datetime().transform((value) => new Date(value)),
      })
      .nullable(),
  }),
  z.object({
    valueType: z.literal('SELECT_STRING'),
    values: z.array(z.string()).nullable(),
  }),
  z.object({
    valueType: z.literal('SELECT_NUMBER'),
    values: z.array(z.string()).nullable(),
  }),
  z.object({
    valueType: z.literal('LINK'),
    values: z.array(z.string()).nullable(),
  }),
  z.object({
    valueType: z.literal('ENTITY'),
    refs: z
      .array(
        z.object({
          entity_id: z.string(),
          entity_type: z.enum(EntityType),
          specific_message_id: z.uuid().nullable().optional(),
        })
      )
      .nullable(),
  }),
]);

type StoredPropertyValue = z.output<typeof propertyValue>;

/**
 * Drafts and template buffers saved before agents moved to the Agent field
 * can hold an agent (`bot|`) in Assignees, which the server now refuses. The
 * first one moves to Agent unless Agent is already set; the rest are dropped.
 */
export function moveAgentsOutOfAssignees<
  Values extends Record<string, StoredPropertyValue>,
>(values: Values): Values {
  const assignees = values[SYSTEM_PROPERTY_IDS.ASSIGNEES];
  if (assignees?.valueType !== 'ENTITY' || !assignees.refs) return values;
  const agentId = assignees.refs.find((ref) =>
    isBotPrincipalId(ref.entity_id)
  )?.entity_id;
  if (!agentId) return values;
  const agent = values[SYSTEM_PROPERTY_IDS.AGENT];
  const hasAgent = agent?.valueType === 'ENTITY' && !!agent.refs?.length;
  return {
    ...values,
    [SYSTEM_PROPERTY_IDS.ASSIGNEES]: {
      valueType: 'ENTITY',
      refs: assignees.refs.filter((ref) => !isBotPrincipalId(ref.entity_id)),
    },
    ...(hasAgent
      ? {}
      : {
          [SYSTEM_PROPERTY_IDS.AGENT]: {
            valueType: 'ENTITY',
            refs: [{ entity_id: agentId, entity_type: 'USER' }],
          },
        }),
  };
}

const propertyValues = z
  .record(z.string(), propertyValue)
  .transform(moveAgentsOutOfAssignees);

// Preserve each Lexical node's additional payload. Malformed editor envelopes
// fall back to the saved Markdown instead of making the draft unrecoverable.
const editorState = z.object({
  root: z.looseObject({
    type: z.literal('root'),
    version: z.number(),
    children: z.array(z.looseObject({ type: z.string(), version: z.number() })),
    direction: z.enum(['ltr', 'rtl']).nullable(),
    format: z.enum(['', 'left', 'start', 'center', 'right', 'end', 'justify']),
    indent: z.number(),
  }),
});

const templateDate = z.discriminatedUnion('type', [
  z.object({
    type: z.literal('relative'),
    days: z.number().int().min(-3660).max(3660),
  }),
  z.object({ type: z.literal('fixed'), date: z.iso.date() }),
]);
const templateDates = z.object({
  start: templateDate.nullable().optional(),
  due: templateDate.nullable().optional(),
});
const templateDateState = z.object({
  dates: templateDates.optional(),
  appliedAt: z.iso.datetime(),
});
const templateContents = z
  .object({
    title: z.string().optional(),
    shareWithTeam: z.boolean().optional(),
    dates: templateDates.optional(),
    propertyIds: z.array(z.string()),
    propertyDefaults: propertyValues,
    descriptionMarkdown: z.string(),
  })
  .transform((contents) =>
    // A template that now sets Agent lists it among its properties.
    contents.propertyDefaults[SYSTEM_PROPERTY_IDS.AGENT] &&
    !contents.propertyIds.includes(SYSTEM_PROPERTY_IDS.AGENT)
      ? {
          ...contents,
          propertyIds: [...contents.propertyIds, SYSTEM_PROPERTY_IDS.AGENT],
        }
      : contents
  );

const savedTemplate = z.object({
  id: z.string(),
  name: z.string(),
  teamId: z.string().nullable(),
  revision: z.number(),
  contents: templateContents,
});

const templateSelection = z.discriminatedUnion('kind', [
  z.object({ kind: z.literal('none') }),
  z.object({
    kind: z.literal('new'),
    creationId: z.string().uuid(),
    name: z.string(),
    teamId: z.string().nullable(),
  }),
  z.object({ kind: z.literal('saved'), template: savedTemplate }),
  z.object({
    kind: z.literal('editing'),
    template: savedTemplate,
    name: z.string(),
  }),
]);

export const taskComposerDraftSchema = z.object({
  title: z.string(),
  shareWithTeam: z.boolean().optional(),
  templateSelection: templateSelection.optional(),
  templateEditor: z
    .object({
      selection: z.discriminatedUnion('kind', [
        templateSelection.options[1],
        templateSelection.options[3],
      ]),
      contents: templateContents,
      templateDateState: templateDateState.optional(),
      baseline: z.string().optional(),
      request: z
        .object({
          creationId: z.uuid(),
          name: z.string(),
          teamId: z.string().nullable(),
          contents: templateContents,
        })
        .optional(),
    })
    .optional(),
  templateBaseline: templateContents.optional(),
  templateDateState: templateDateState.optional(),
  content: z.string(),
  editorState: editorState.optional().catch(undefined),
  propertyValues,
  visiblePropertyIds: z.array(z.string()).optional(),
});

export const taskSubmissionSchema = z.object({
  id: z.string(),
  userId: z.string(),
  contextKey: z.string().optional(),
  draft: taskComposerDraftSchema,
  shareWithTeam: z.boolean(),
});
