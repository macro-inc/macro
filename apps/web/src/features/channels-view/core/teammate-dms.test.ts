import { describe, expect, it } from 'vitest';
import { listedInChat } from './teammate-dms';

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
