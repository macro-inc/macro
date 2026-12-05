import { describe, expect, it, vi } from 'vitest';
import { createOpenTeammateDm } from './open-teammate-dm';

type FakeSplit = { id: string; content: { type: 'component'; id: string } };

function fakeLayout(splits: FakeSplit[]) {
  let open = [...splits];
  const opened: string[] = [];
  return {
    opened,
    ids: () => open.map((split) => split.id),
    splits: {
      splits: () => open,
      removeSplit: (id: string) => {
        open = open.filter((split) => split.id !== id);
      },
    },
    layout: {
      openWithSplit: (content: { id: string }) => {
        opened.push(content.id);
        return { status: 'opened' as const };
      },
    },
  };
}

const SCREEN: FakeSplit = {
  id: 'split-screen',
  content: { type: 'component', id: 'agent-screen' },
};
const AGENTS: FakeSplit = {
  id: 'split-agents',
  content: { type: 'component', id: 'agents-session~agent-dms~dm-timmy' },
};

vi.mock('@core/util/open-team-agent-direct-message', () => ({
  openTeamAgentDirectMessage: vi.fn(),
}));

describe('createOpenTeammateDm', () => {
  it('opens an agent being invited without the last teammate’s screen beside it', () => {
    const fake = fakeLayout([AGENTS, SCREEN]);
    const dm = createOpenTeammateDm({
      // @ts-expect-error: only what showing a DM reads of the split manager
      layout: fake.layout,
      // @ts-expect-error: only a split's id and content
      splits: fake.splits,
      currentId: () => AGENTS.content.id,
    });
    dm.show('agent-draft-1');
    expect(fake.ids()).toEqual(['split-agents']);
    expect(fake.opened).toEqual(['agents-session~agent-dms~agent-draft-1']);
  });

  it('keeps the screen beside a teammate’s DM', () => {
    const fake = fakeLayout([AGENTS, SCREEN]);
    const dm = createOpenTeammateDm({
      // @ts-expect-error: only what showing a DM reads of the split manager
      layout: fake.layout,
      // @ts-expect-error: only a split's id and content
      splits: fake.splits,
      currentId: () => AGENTS.content.id,
    });
    dm.show('dm-moss');
    expect(fake.ids()).toEqual(['split-agents', 'split-screen']);
  });
});
