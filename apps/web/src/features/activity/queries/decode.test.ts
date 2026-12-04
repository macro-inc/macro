import { describe, expect, it } from 'vitest';
import { decodeActivityEvent, decodeToolEntityType } from './decode';
import {
  callStartedEvent,
  createdEvent,
  databaseCreatedEvent,
  deletedEvent,
  editedEvent,
  formRespondedEvent,
  messagedEvent,
  openedEvent,
  participantAddedEvent,
  participantRemovedEvent,
  propertyChangedEvent,
  recordMergedEvent,
  sentEvent,
  timeLoggedEvent,
  unknownActionEvent,
  unsupportedEntityEvent,
} from './fixtures';

describe('decodeActivityEvent', () => {
  it.each([
    [createdEvent, { kind: 'created' as const }],
    [editedEvent, { kind: 'edited' as const }],
    [openedEvent, { kind: 'opened' as const }],
    [deletedEvent, { kind: 'deleted' as const }],
    [messagedEvent, { kind: 'messaged' as const }],
    [sentEvent, { kind: 'email-sent' as const }],
    [callStartedEvent, { kind: 'call-started' as const }],
    [formRespondedEvent, { kind: 'responded' as const }],
    [
      propertyChangedEvent,
      {
        kind: 'property-changed' as const,
        property: 'prop-1',
        from: null,
        to: 'Done',
      },
    ],
    [
      participantAddedEvent,
      {
        kind: 'participant-added' as const,
        participant: 'macro|sarah@example.com',
      },
    ],
    [
      participantRemovedEvent,
      {
        kind: 'participant-removed' as const,
        participant: 'macro|sarah@example.com',
      },
    ],
    [
      timeLoggedEvent,
      {
        kind: 'time-logged' as const,
        minutes: 90,
        entryDate: '2026-11-20',
        source: 'timer' as const,
      },
    ],
  ] as const)('decodes $0.id', (fragment, action) => {
    expect(decodeActivityEvent(fragment).action).toEqual(action);
  });

  it('maps supported entity types onto the owned vocabulary', () => {
    expect(decodeActivityEvent(createdEvent).entityType).toBe('document');
    expect(decodeActivityEvent(messagedEvent).entityType).toBe('channel');
    expect(decodeActivityEvent(sentEvent).entityType).toBe('email-thread');
    expect(decodeActivityEvent(databaseCreatedEvent).entityType).toBe(
      'database'
    );
  });

  it('keeps the unknown-action tag so describeAction can humanize it', () => {
    expect(decodeActivityEvent(unknownActionEvent)).toEqual({
      id: 'evt-11',
      actorId: 'macro|sarah@example.com',
      entityId: 'doc-1',
      entityType: 'document',
      occurredAt: '2026-08-21T12:00:00.000Z',
      action: { kind: 'unknown', tag: 'transmogrified_thoroughly' },
    });
  });

  it('does not leak an unsupported entity as a reference type', () => {
    expect(decodeActivityEvent(unsupportedEntityEvent).entityType).toEqual({
      kind: 'unsupported',
      raw: 'TEAM',
    });
  });

  it('decodes CRM people and companies, so their rows can name them', () => {
    expect(
      decodeActivityEvent({ ...createdEvent, entityType: 'CRM_CONTACT' })
        .entityType
    ).toBe('crm-contact');
    expect(
      decodeActivityEvent({ ...createdEvent, entityType: 'CRM_COMPANY' })
        .entityType
    ).toBe('crm-company');
  });

  it('decodes database activity now that its editor is available', () => {
    expect(
      decodeActivityEvent({ ...createdEvent, entityType: 'DATABASE' })
        .entityType
    ).toBe('database');
  });

  it('never drops a row when the action typename is unrecognized', () => {
    const fragment = {
      ...createdEvent,
      action: { __typename: 'GraphqlActivityTimeTravelled' },
    } as unknown as typeof createdEvent;

    expect(decodeActivityEvent(fragment).action).toEqual({
      kind: 'unknown',
      tag: 'GraphqlActivityTimeTravelled',
    });
  });
});

it('decodes a form as its own entity type', () => {
  expect(decodeActivityEvent(formRespondedEvent).entityType).toBe('form');
});

describe('decodeActivityEvent merges', () => {
  it('keeps what a merge merged and the values it dropped', () => {
    expect(decodeActivityEvent(recordMergedEvent)?.action).toEqual({
      kind: 'record-merged',
      merged: [
        { id: 'company-old', name: 'Old Co' },
        { id: 'company-other', name: null },
      ],
      dropped: [
        {
          property: 'tier',
          record: 'company-old',
          value: { type: 'String', value: 'Silver' },
        },
      ],
    });
  });
});

describe('decodeToolEntityType', () => {
  it("reads the agent tool's snake-case names, CRM records included", () => {
    expect(decodeToolEntityType('email_thread')).toBe('email-thread');
    expect(decodeToolEntityType('crm_contact')).toBe('crm-contact');
    expect(decodeToolEntityType('crm_company')).toBe('crm-company');
    expect(decodeToolEntityType('team')).toEqual({
      kind: 'unsupported',
      raw: 'team',
    });
  });
});
