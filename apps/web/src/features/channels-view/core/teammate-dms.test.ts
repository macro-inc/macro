import { describe, expect, it } from 'vitest';
import { dmPartnerId, listedInChat } from './teammate-dms';

const VIEWER = 'macro|me@example.com';
const TEAMMATE = 'macro|ada@example.test';
const REMOVED = 'macro|tim@example.test';
const PERSON = 'macro|sam@example.com';

const partners = {
  viewerId: VIEWER,
  teammateIds: new Set([TEAMMATE]),
  isRemovedAgent: (userId: string) => userId === REMOVED,
};

describe('listedInChat', () => {
  it('leaves out DMs with agent teammates and removed teammates', () => {
    expect(
      listedInChat(
        { channelType: 'direct_message', participantIds: [VIEWER, TEAMMATE] },
        partners
      )
    ).toBe(false);
    expect(
      listedInChat(
        { channelType: 'direct_message', participantIds: [VIEWER, REMOVED] },
        partners
      )
    ).toBe(false);
  });

  it('lists DMs with people, channels, and a DM with no participants yet', () => {
    expect(
      listedInChat(
        { channelType: 'direct_message', participantIds: [VIEWER, PERSON] },
        partners
      )
    ).toBe(true);
    expect(
      listedInChat(
        { channelType: 'private', participantIds: [VIEWER, TEAMMATE] },
        partners
      )
    ).toBe(true);
    expect(
      listedInChat(
        { channelType: 'direct_message', participantIds: [] },
        partners
      )
    ).toBe(true);
  });

  it('lists the viewer’s own DM when the viewer is a teammate', () => {
    expect(
      listedInChat(
        { channelType: 'direct_message', participantIds: [TEAMMATE, PERSON] },
        { ...partners, viewerId: TEAMMATE }
      )
    ).toBe(true);
  });
});

describe('dmPartnerId', () => {
  it('names the other person in the viewer’s 1:1 DM', () => {
    expect(
      dmPartnerId(
        { channelType: 'direct_message', participantIds: [VIEWER, TEAMMATE] },
        VIEWER
      )
    ).toBe(TEAMMATE);
  });

  it('names no one in a two-person channel that is not a DM', () => {
    expect(
      dmPartnerId(
        { channelType: 'private', participantIds: [VIEWER, TEAMMATE] },
        VIEWER
      )
    ).toBeUndefined();
  });

  it('names no one without exactly the viewer and one other', () => {
    expect(
      dmPartnerId(
        {
          channelType: 'direct_message',
          participantIds: [VIEWER, TEAMMATE, PERSON],
        },
        VIEWER
      )
    ).toBeUndefined();
    expect(
      dmPartnerId(
        { channelType: 'direct_message', participantIds: [TEAMMATE, PERSON] },
        VIEWER
      )
    ).toBeUndefined();
  });
});
