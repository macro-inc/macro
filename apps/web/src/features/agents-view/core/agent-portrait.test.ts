import { describe, expect, it } from 'vitest';
import {
  assignAgentPortraits,
  nextAgentPortrait,
  PORTRAIT_PALETTES,
} from './agent-portrait';

function agents(count: number) {
  return Array.from({ length: count }, (_, index) => ({
    id: `0190a000-0000-7000-8000-${String(index).padStart(12, '0')}`,
    createdAt: 1_000 + index,
  }));
}

describe('assignAgentPortraits', () => {
  it('gives every agent its own hue until all hues are in use', () => {
    const portraits = assignAgentPortraits(agents(PORTRAIT_PALETTES.length));
    const hues = [...portraits.values()].map((item) => item.palette.name);

    expect(new Set(hues).size).toBe(PORTRAIT_PALETTES.length);
  });

  it('repeats a hue only with a different eye tilt', () => {
    const portraits = [...assignAgentPortraits(agents(18)).values()];
    const looks = portraits.map(
      (item) => `${item.palette.name}:${item.eyeTilt}`
    );

    expect(new Set(looks).size).toBe(18);
  });

  it('deals by creation time, whatever order the agents arrive in', () => {
    const [first, second, third] = agents(3);
    const forward = assignAgentPortraits([first, second, third]);
    const shuffled = assignAgentPortraits([third, first, second]);

    expect(shuffled.get(first.id)).toEqual(forward.get(first.id));
    expect(shuffled.get(third.id)).toEqual(forward.get(third.id));
  });

  it('keeps older portraits when an agent is added and previews the new one', () => {
    const existing = agents(4);
    const before = assignAgentPortraits(existing);
    const created = { id: 'new-agent', createdAt: 9_999 };
    const after = assignAgentPortraits([...existing, created]);

    for (const agent of existing) {
      expect(after.get(agent.id)).toEqual(before.get(agent.id));
    }
    expect(after.get(created.id)).toEqual(nextAgentPortrait(existing.length));
  });

  it('wears a picked look in place of the dealt one, keeping the eyes', () => {
    const [first, second] = agents(2);
    const dealt = assignAgentPortraits([first, second]);
    const picked = assignAgentPortraits([first, second], (id) =>
      id === second.id ? { colour: 'rose', background: 'orbit' } : undefined
    );

    expect(picked.get(first.id)).toEqual(dealt.get(first.id));
    expect(picked.get(second.id)?.palette.name).toBe('rose');
    expect(picked.get(second.id)?.background).toBe('orbit');
    expect(picked.get(second.id)?.eyeTilt).toBe(dealt.get(second.id)?.eyeTilt);
  });

  it('places agents of unknown age after the dated ones, in given order', () => {
    const portraits = assignAgentPortraits([
      { id: 'undated' },
      { id: 'dated', createdAt: 5 },
    ]);

    expect(portraits.get('dated')?.palette.name).toBe('blue');
    expect(portraits.get('undated')?.palette.name).toBe('teal');
  });
});
