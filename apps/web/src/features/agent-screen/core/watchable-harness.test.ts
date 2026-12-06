import { describe, expect, it } from 'vitest';
import { type ListedHarness, watchableHarnessId } from './watchable-harness';

const HARNESSES: ListedHarness[] = [
  { id: 'h-ada', team_agent_user_id: 'macro|ada@agents.test', access: 'owner' },
  { id: 'h-bo', team_agent_user_id: 'macro|bo@agents.test', access: 'none' },
];

describe('watchableHarnessId', () => {
  it('offers the screen of an agent the viewer may watch', () => {
    expect(watchableHarnessId(HARNESSES, 'macro|ada@agents.test', false)).toBe(
      'h-ada'
    );
  });

  it('offers none for a removed agent, a computer without access, or a person', () => {
    expect(
      watchableHarnessId(HARNESSES, 'macro|ada@agents.test', true)
    ).toBeUndefined();
    expect(
      watchableHarnessId(HARNESSES, 'macro|bo@agents.test', false)
    ).toBeUndefined();
    expect(
      watchableHarnessId(HARNESSES, 'macro|sam@example.com', false)
    ).toBeUndefined();
  });
});
