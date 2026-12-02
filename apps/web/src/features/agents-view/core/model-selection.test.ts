import { CURSOR_BOT_ID } from '@core/constant/cursorAgent';
import { expect, it } from 'vitest';
import { modelSelection } from './model-selection';
import { buildAgentRoster } from './roster';

it('finds Grok Build by its former name, Cursor', () => {
  const roster = buildAgentRoster({
    agents: [],
    runtimes: [],
    cursorConnected: true,
    cursorNeedsConnection: false,
  });

  const found = modelSelection([], roster, 'cur').agents;

  expect(found.map((agent) => [agent.id, agent.name])).toEqual([
    [CURSOR_BOT_ID, 'Grok Build'],
  ]);
});
