import { mentionPeopleMembers } from '@core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention';
import type { MessageParent } from '@service-storage/messages';
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, expect, it, vi } from 'vitest';
import { useMessageParticipants } from './use-message-participants';

const team = vi.hoisted(() => ({ pending: false }));
const channel = vi.hoisted(() => ({ loaded: true, failed: false }));
beforeEach(() => {
  team.pending = false;
  channel.loaded = true;
  channel.failed = false;
});

vi.mock('./use-channel-participants', () => ({
  useChannelParticipants: (channelId: () => string) => ({
    users: () =>
      channelId()
        ? [{ id: 'macro|member@example.com', email: '', name: 'Member' }]
        : [],
    ids: () => [],
    loaded: () => channel.loaded,
    failed: () => channel.failed,
    retry: async () => {},
  }),
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    get isPending() {
      return team.pending;
    },
    data: {
      members: [
        { user_id: 'macro|seller@example.com' },
        { user_id: 'macro|owner@example.com' },
      ],
    },
  }),
}));

it('does not widen a pending CRM roster into the personal directory', () => {
  team.pending = true;
  createRoot((dispose) => {
    try {
      const participants = useMessageParticipants(() => ({
        type: 'crm_contact',
        id: 'record',
      }));
      expect(participants()).toEqual([]);
    } finally {
      dispose();
    }
  });
});

it('keeps CRM/channel rosters scoped and delegates discussion people to bounded search', () => {
  createRoot((dispose) => {
    const [parent, setParent] = createSignal<MessageParent>({
      type: 'crm_company',
      id: 'company',
    });
    const participants = useMessageParticipants(parent);
    const ids = () =>
      mentionPeopleMembers(participants()).map((user) => user.id);

    expect(ids()).toEqual([
      'macro|seller@example.com',
      'macro|owner@example.com',
    ]);
    expect(mentionPeopleMembers(participants())[0]?.email).toBe(
      'seller@example.com'
    );

    setParent({ type: 'crm_contact', id: 'contact' });
    expect(ids()).toEqual([
      'macro|seller@example.com',
      'macro|owner@example.com',
    ]);

    setParent({ type: 'document', id: 'document' });
    expect(participants()).toBeUndefined();

    setParent({ type: 'call', id: 'call' });
    expect(participants()).toBeUndefined();
    setParent({ type: 'initiative', id: 'project' });
    expect(participants()).toBeUndefined();

    setParent({ type: 'channel', id: 'channel' });
    expect(ids()).toEqual(['macro|member@example.com']);
    dispose();
  });
});

it("offers a channel's members, waits while they load, and says when reading them failed", () => {
  createRoot((dispose) => {
    const participants = useMessageParticipants(() => ({
      type: 'channel',
      id: 'channel',
    }));
    expect(participants()).toMatchObject({
      kind: 'conversation',
      members: [{ id: 'macro|member@example.com', email: '', name: 'Member' }],
      failed: false,
    });
    dispose();
  });
  channel.loaded = false;
  createRoot((dispose) => {
    const participants = useMessageParticipants(() => ({
      type: 'channel',
      id: 'channel',
    }));
    expect(participants()).toMatchObject({
      kind: 'conversation',
      members: undefined,
    });
    dispose();
  });
  channel.failed = true;
  createRoot((dispose) => {
    const participants = useMessageParticipants(() => ({
      type: 'channel',
      id: 'channel',
    }));
    expect(participants()).toMatchObject({ members: undefined, failed: true });
    dispose();
  });
});
