/**
 * @vitest-environment jsdom
 */

import { staticFileSizedUrl } from '@core/constant/servers';
import { botProfileKeys } from '@queries/bots/keys';
import type { BotProfile } from '@queries/bots/profiles';
import { render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { afterEach, describe, expect, it } from 'vitest';
import { AssigneeAvatar } from './AgentPortrait';

const BOT_ID = '0193fd84-36d7-7fe1-914e-6b9fdbb208c8';
let queryClient: QueryClient;

/** An assignee avatar for the agent, its profile already in the cache. */
function renderAgentAvatar(profile: BotProfile) {
  queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false, staleTime: Infinity } },
  });
  queryClient.setQueryData(botProfileKeys.detail(BOT_ID).queryKey, profile);
  return render(() => (
    <QueryClientProvider client={queryClient}>
      <AssigneeAvatar id={`bot|${BOT_ID}`} size="sm" suppressClick />
    </QueryClientProvider>
  ));
}

afterEach(() => queryClient.clear());

describe('AssigneeAvatar for an agent', () => {
  it('is an avatar like a person, so stacks ring it and badges pad it', () => {
    const { container } = renderAgentAvatar({
      name: 'Research agent',
      avatarUrl: undefined,
      deleted: false,
    });
    const avatar = container.querySelector('[data-agent-portrait]');
    expect(avatar?.getAttribute('data-slot')).toBe('avatar');
    expect(avatar?.textContent).toBe('R');
    expect(avatar?.querySelector('svg')).toBeNull();
  });

  it("shows the agent's photo at the size a person's gets", () => {
    const url = 'https://example.com/research.png';
    const { container } = renderAgentAvatar({
      name: 'Research agent',
      avatarUrl: url,
      deleted: false,
    });
    const image = container.querySelector('[data-agent-portrait] img');
    expect(image?.getAttribute('src')).toBe(staticFileSizedUrl(url, 'small'));
  });
});
