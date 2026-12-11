import { describe, expect, it } from 'vitest';
import { directMessageGroup, dmPartnerId, listedInChat } from './teammate-dms';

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

describe('directMessageGroup', () => {
  const team = new Set([VIEWER, 'macro|ada@example.com']);
  const dm = (partner: string, hasMessages: boolean) => ({
    channelType: 'direct_message' as const,
    participantIds: [VIEWER, partner],
    hasMessages,
  });

  it('puts a DM with someone on the team in Team, written in or not', () => {
    expect(
      directMessageGroup(dm('macro|ada@example.com', true), VIEWER, team)
    ).toBe('team');
    expect(
      directMessageGroup(dm('macro|ada@example.com', false), VIEWER, team)
    ).toBe('team');
  });

  it('matches the team roster whatever the case of the DM’s ids', () => {
    expect(
      directMessageGroup(dm('macro|Ada@Example.com', false), VIEWER, team)
    ).toBe('team');
  });

  it('puts a DM with anyone else in External once someone has written in it', () => {
    expect(directMessageGroup(dm(PERSON, true), VIEWER, team)).toBe('external');
    expect(directMessageGroup(dm(PERSON, false), VIEWER, team)).toBeUndefined();
  });

  it('puts a DM whose other person it can’t name in External', () => {
    expect(
      directMessageGroup(
        {
          channelType: 'direct_message',
          participantIds: [VIEWER, PERSON, 'macro|left@example.com'],
          hasMessages: true,
        },
        VIEWER,
        team
      )
    ).toBe('external');
  });
});
