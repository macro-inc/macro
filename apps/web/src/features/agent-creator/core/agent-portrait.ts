import { type AgentLook, PORTRAIT_COLOURS } from '@macro-inc/agent-portrait';

/** A look for a new agent: a colour at random, over waves. */
export function randomLook(random: () => number = Math.random): AgentLook {
  const colour =
    PORTRAIT_COLOURS[Math.floor(random() * PORTRAIT_COLOURS.length)] ??
    PORTRAIT_COLOURS[0];
  return { colour, background: 'waves' };
}
