import { createSearchParamsCodec } from '@app/lib/split-router';
import { describe, expect, it } from 'vitest';
import {
  AGENT_PERMISSIONS_SEARCH,
  agentPermissionsSearchParams,
} from './settings-link';

describe('agentPermissionsSearchParams', () => {
  it('reads back on the Agents page as the agent, open, and the way back', () => {
    const codec = createSearchParamsCodec(AGENT_PERMISSIONS_SEARCH);
    const params = agentPermissionsSearchParams('bot-1', {
      returnTo: '/app/agents/s-1',
    });
    expect(codec.parse(params)).toEqual({
      valid: true,
      value: {
        agent: 'bot-1',
        permissions: 'open',
        returnTo: '/app/agents/s-1',
      },
    });
  });
});
