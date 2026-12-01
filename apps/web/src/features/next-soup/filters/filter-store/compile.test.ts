import { describe, expect, it } from 'vitest';
import { defineQueryFilters, queryStateFrom } from './compile';
import type { FieldName } from './types';

const NIL_UUID = '00000000-0000-0000-0000-000000000000';

/** The ID field of each target `defineQueryFilters` scopes out. */
const ID_FIELDS = [
  'documentId',
  'calendarEventId',
  'threadId',
  'channelId',
  'channelThreadId',
  'chatId',
  'folderId',
  'callId',
  'foreignEntityRecordId',
  'crmCompanyId',
] as const;

/** Each filter field, by the ID field of the target it filters. */
const FIELDS_BY_TARGET: Record<
  (typeof ID_FIELDS)[number] | 'none',
  FieldName[]
> = {
  documentId: [
    'documentId',
    'fileType',
    'fileAssoc',
    'subType',
    'projectId',
    'documentOwnerId',
    'documentSeen',
    'documentDone',
    'documentImportance',
    'isEmailAttachment',
    'documentCreatedAt',
    'documentUpdatedAt',
  ],
  calendarEventId: [
    'calendarEventId',
    'calendarEventSeen',
    'calendarEventDone',
  ],
  threadId: [
    'threadId',
    'emailLinkId',
    'emailSeen',
    'emailDone',
    'emailImportance',
    'emailProjectId',
    'emailSender',
    'emailShared',
    'emailCalendarOnly',
    'emailUpdatedAt',
  ],
  channelId: [
    'channelId',
    'channelType',
    'channelSeen',
    'channelDone',
    'channelImportance',
    'channelIsParticipant',
    'channelSenderId',
    'channelMessageThreadId',
  ],
  channelThreadId: [
    'channelThreadId',
    'channelThreadRootSenderId',
    'channelThreadParticipantId',
    'channelThreadSeen',
    'channelThreadDone',
  ],
  chatId: [
    'chatId',
    'chatOwnerId',
    'chatProjectId',
    'chatSeen',
    'chatDone',
    'chatCreatedAt',
    'chatUpdatedAt',
  ],
  folderId: [
    'folderId',
    'folderOwnerId',
    'folderSeen',
    'folderDone',
    'folderCreatedAt',
    'folderUpdatedAt',
  ],
  callId: [
    'callId',
    'callChannelId',
    'callSpeakerId',
    'callStatus',
    'callAttended',
  ],
  foreignEntityRecordId: [
    'foreignEntityRecordId',
    'foreignEntitySource',
    'foreignEntitySeen',
    'foreignEntityDone',
    'foreignEntityIncludesMe',
  ],
  crmCompanyId: ['crmCompanyId', 'crmCompanyHidden', 'crmCompanySearch'],
  // Opt-in targets have no match-nothing ID filter to leave out.
  none: [
    'initiativeSeen',
    'initiativeDone',
    'crmContactHidden',
    'crmContactTeamId',
    'crmContactSearch',
    'agentSessionId',
    'agentSessionOwnerId',
    'includeAgentSessions',
    'properties',
    'tagFilters',
    'tagFilterMode',
  ],
};

/** The ID fields `defineQueryFilters` set to match nothing. */
const scopedOut = (include: Record<string, unknown> | undefined) =>
  ID_FIELDS.filter(
    (field) => JSON.stringify(include?.[field]) === JSON.stringify([NIL_UUID])
  );

describe('defineQueryFilters', () => {
  it('treats emailView as referencing the email target', () => {
    const query = defineQueryFilters({ emailView: 'sent' });

    // No match-nothing filter on the email target itself...
    expect(query.include?.threadId).toBeUndefined();
    // ...while other entity targets are still excluded.
    expect(query.include?.documentId).toEqual([NIL_UUID]);
    expect(query.include?.calendarEventId).toEqual([NIL_UUID]);
    expect(query.include?.chatId).toEqual([NIL_UUID]);
  });

  it('stuffs match-nothing filters on all targets when nothing is referenced', () => {
    const query = defineQueryFilters({});

    expect(query.include?.threadId).toEqual([NIL_UUID]);
    expect(query.include?.documentId).toEqual([NIL_UUID]);
    expect(query.include?.calendarEventId).toEqual([NIL_UUID]);
  });

  it('treats calendar event ids as referencing the calendar target', () => {
    const query = defineQueryFilters({
      exclude: { calendarEventId: [NIL_UUID] },
    });

    expect(query.include?.calendarEventId).toBeUndefined();
    expect(query.include?.documentId).toEqual([NIL_UUID]);
  });

  describe.each(Object.entries(FIELDS_BY_TARGET))(
    'a filter on the %s target',
    (idField, fields) => {
      const expected = ID_FIELDS.filter((field) => field !== idField);
      it.each(fields)('%s leaves only its own target in', (field) => {
        for (const side of ['include', 'exclude'] as const) {
          const query = defineQueryFilters({ [side]: { [field]: ['x'] } });
          expect(scopedOut(query.include)).toEqual(
            expected.filter((id) => id !== field)
          );
        }
      });
    }
  );

  it('leaves the targets named by skip options in', () => {
    const query = defineQueryFilters(
      { include: { fileType: ['pdf'] } },
      { skipTargets: ['cf'], skipTargetsFrom: { include: { callId: ['c'] } } }
    );
    expect(scopedOut(query.include)).toEqual(
      ID_FIELDS.filter(
        (field) => !['documentId', 'chatId', 'callId'].includes(field)
      )
    );
  });
});

describe('queryStateFrom', () => {
  it('normalizes query documentWhere into QueryState', () => {
    expect(
      queryStateFrom({
        documentWhere: { include: { fileType: ['pdf'] } },
      }).documentWhere
    ).toEqual([{ include: { fileType: ['pdf'] } }]);
  });
});
