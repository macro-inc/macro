import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it } from 'vitest';
import { taskComposerDraftSchema } from './taskComposerDraftSchema';

const PERSON = 'macro|person@example.com';
const AGENT = 'bot|00000000-0000-0000-0000-000000000001';
const OTHER = 'bot|00000000-0000-0000-0000-000000000002';
const user = (entity_id: string) => ({ entity_id, entity_type: 'USER' });
const entity = (...ids: string[]) => ({
  valueType: 'ENTITY',
  refs: ids.map(user),
});

const draft = (propertyValues: Record<string, unknown>) => ({
  title: 'Draft',
  content: '',
  propertyValues,
});

describe('a draft saved with agents among its assignees', () => {
  it('moves the first agent to Agent and keeps the people', () => {
    const parsed = taskComposerDraftSchema.parse(
      draft({ [SYSTEM_PROPERTY_IDS.ASSIGNEES]: entity(PERSON, AGENT, OTHER) })
    );
    expect(parsed.propertyValues[SYSTEM_PROPERTY_IDS.ASSIGNEES]).toEqual(
      entity(PERSON)
    );
    expect(parsed.propertyValues[SYSTEM_PROPERTY_IDS.AGENT]).toEqual(
      entity(AGENT)
    );
  });

  it('drops the agent when the draft already has its own Agent', () => {
    const parsed = taskComposerDraftSchema.parse(
      draft({
        [SYSTEM_PROPERTY_IDS.ASSIGNEES]: entity(AGENT),
        [SYSTEM_PROPERTY_IDS.AGENT]: entity(OTHER),
      })
    );
    expect(parsed.propertyValues[SYSTEM_PROPERTY_IDS.ASSIGNEES]).toEqual(
      entity()
    );
    expect(parsed.propertyValues[SYSTEM_PROPERTY_IDS.AGENT]).toEqual(
      entity(OTHER)
    );
  });

  it('moves a template buffer’s agent and lists Agent among its properties', () => {
    const parsed = taskComposerDraftSchema.parse({
      ...draft({}),
      templateBaseline: {
        propertyIds: [SYSTEM_PROPERTY_IDS.ASSIGNEES],
        propertyDefaults: {
          [SYSTEM_PROPERTY_IDS.ASSIGNEES]: entity(AGENT),
        },
        descriptionMarkdown: '',
      },
    });
    expect(parsed.templateBaseline?.propertyDefaults).toEqual({
      [SYSTEM_PROPERTY_IDS.ASSIGNEES]: entity(),
      [SYSTEM_PROPERTY_IDS.AGENT]: entity(AGENT),
    });
    expect(parsed.templateBaseline?.propertyIds).toEqual([
      SYSTEM_PROPERTY_IDS.ASSIGNEES,
      SYSTEM_PROPERTY_IDS.AGENT,
    ]);
  });

  it('leaves a draft without agents as it was', () => {
    const values = { [SYSTEM_PROPERTY_IDS.ASSIGNEES]: entity(PERSON) };
    expect(taskComposerDraftSchema.parse(draft(values)).propertyValues).toEqual(
      values
    );
  });
});
