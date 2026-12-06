import type { IUser } from '@core/user';
import { describe, expect, it } from 'vitest';
import {
  agentMenuSections,
  assigneeOptions,
  assigneeSections,
  outsideTeamTest,
  pickedOutsiders,
} from './assignee-options';

const viewer = 'macro|viewer@example.com';
const teammate = 'macro|teammate@example.com';
const contractor = 'macro|contractor@example.com';
const freelancer = 'macro|freelancer@example.com';
const agent = 'bot|00000000-0000-0000-0000-000000000101';

const user = (id: string, name: string): IUser => ({ id, name, email: '' });
const team = [user(viewer, 'Viewer'), user(teammate, 'Teammate')];
const agents = [user(agent, 'Codex')];
const ids = (users: IUser[]) => users.map((option) => option.id);

describe('assigneeOptions', () => {
  it('lists the team, then people outside it once, then agents', () => {
    const options = assigneeOptions({
      team,
      agents,
      outsideIds: [contractor, viewer, teammate, agent, freelancer, contractor],
      named: [user(contractor, 'Casey Contractor')],
      retainedIds: [],
      viewerId: viewer,
    });

    expect(ids(options)).toEqual([
      viewer,
      teammate,
      contractor,
      freelancer,
      agent,
    ]);
    expect(options[2]?.name).toBe('Casey Contractor');
    expect(options[3]?.name).not.toBe('');
  });

  it('keeps a selected outsider listed without repeating them', () => {
    const options = assigneeOptions({
      team,
      agents,
      outsideIds: [contractor],
      named: [],
      retainedIds: [contractor, freelancer],
      viewerId: viewer,
    });

    expect(ids(options)).toEqual([
      viewer,
      teammate,
      contractor,
      freelancer,
      agent,
    ]);
  });

  it('lists an outsider just picked by their address under the name the picker showed, with nothing else keeping picks listed', () => {
    const named = [user(contractor, 'Casey Contractor')];
    const picked = pickedOutsiders(
      [
        { id: freelancer, name: 'Free Lancer' },
        { id: teammate, name: 'Someone else' },
        { id: agent, name: 'Another agent' },
        { id: contractor, name: 'Old name' },
      ],
      { team, viewerId: viewer }
    );
    const options = assigneeOptions({
      team,
      agents,
      outsideIds: picked.map((option) => option.id),
      named: [...named, ...picked],
      retainedIds: [],
      viewerId: viewer,
    });

    expect(options.map((option) => [option.id, option.name])).toEqual([
      [viewer, 'Viewer'],
      [teammate, 'Teammate'],
      [freelancer, 'Free Lancer'],
      [contractor, 'Casey Contractor'],
      [agent, 'Codex'],
    ]);
  });

  it('offers no one outside the team when there is no one to offer', () => {
    const options = assigneeOptions({
      team: [],
      agents,
      outsideIds: [],
      named: [],
      retainedIds: [],
      viewerId: viewer,
    });

    expect(ids(options)).toEqual([viewer, agent]);
  });
});

describe('outsideTeamTest', () => {
  it('marks people off the team, never the viewer or an agent', () => {
    const isOutside = outsideTeamTest(team, viewer);

    expect(isOutside(contractor)).toBe(true);
    expect(isOutside(viewer)).toBe(false);
    expect(isOutside(teammate)).toBe(false);
    expect(isOutside(agent)).toBe(false);
  });

  it('marks no one while the viewer has no team', () => {
    expect(outsideTeamTest([], viewer)(contractor)).toBe(false);
  });
});

describe('assigneeSections', () => {
  const isOutside = outsideTeamTest(team, viewer);

  it('heads the first outside person and draws a line above the next agent', () => {
    expect(
      assigneeSections(
        [viewer, teammate, contractor, freelancer, agent],
        0,
        isOutside
      )
    ).toEqual({ outside: 2, agents: 4 });
  });

  it('skips an outsider pinned among the selections', () => {
    expect(
      assigneeSections(
        [contractor, viewer, teammate, freelancer, agent],
        1,
        isOutside
      )
    ).toEqual({ outside: 3, agents: 4 });
  });

  it('has no sections without an outside person after the pinned rows', () => {
    expect(
      assigneeSections([contractor, viewer, teammate, agent], 1, isOutside)
    ).toEqual({ outside: -1, agents: -1 });
  });

  it('has no agent line when no agent follows', () => {
    expect(
      assigneeSections([viewer, teammate, contractor], 0, isOutside)
    ).toEqual({ outside: 2, agents: -1 });
  });
});

describe('agentMenuSections', () => {
  const secondAgent = 'bot|00000000-0000-0000-0000-000000000102';
  const isOutside = outsideTeamTest(team, viewer);

  it('heads people and agents even with nobody outside the team', () => {
    expect(
      agentMenuSections([viewer, teammate, agent, secondAgent], 0, isOutside)
    ).toEqual({ people: 0, outside: -1, agents: 2 });
  });

  it('heads people outside the team in place of People when they lead', () => {
    expect(agentMenuSections([contractor, agent], 0, isOutside)).toEqual({
      people: -1,
      outside: 0,
      agents: 1,
    });
    expect(
      agentMenuSections([viewer, contractor, agent], 0, isOutside)
    ).toEqual({ people: 0, outside: 1, agents: 2 });
  });

  it('starts Agents at the first agent past the pinned picks', () => {
    expect(agentMenuSections([teammate, viewer, agent], 1, isOutside)).toEqual({
      people: 0,
      outside: -1,
      agents: 2,
    });
  });

  it('has no Agents heading without agents, and no People without people', () => {
    expect(agentMenuSections([viewer], 0, undefined)).toEqual({
      people: 0,
      outside: -1,
      agents: -1,
    });
    expect(agentMenuSections([agent], 0, undefined)).toEqual({
      people: -1,
      outside: -1,
      agents: 0,
    });
  });
});
