/**
 * @vitest-environment jsdom
 */

import { botProfileKeys } from '@queries/bots/keys';
import { render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { afterEach, describe, expect, it } from 'vitest';
import { TaskGroupHeader } from './TaskGroupHeader';

const BOT_ID = '0193fd84-36d7-7fe1-914e-6b9fdbb208c8';
let queryClient: QueryClient;

afterEach(() => queryClient.clear());

describe('TaskGroupHeader grouped by Assignees', () => {
  it("pictures an agent's group with its initial, as its rows do", () => {
    queryClient = new QueryClient({
      defaultOptions: { queries: { retry: false, staleTime: Infinity } },
    });
    queryClient.setQueryData(botProfileKeys.detail(BOT_ID).queryKey, {
      name: 'Research agent',
      avatarUrl: undefined,
      deleted: false,
    });
    const { container, getByText } = render(() => (
      <QueryClientProvider client={queryClient}>
        <TaskGroupHeader
          id="group-agent"
          row={{
            kind: 'group-header',
            id: 'group-agent',
            groupId: `bot|${BOT_ID}`,
            label: `bot|${BOT_ID}`,
            count: 2,
          }}
          groupBy="assignee"
          expanded
          focused={false}
          columnCount={4}
          onToggle={() => {}}
          onFocus={() => {}}
        />
      </QueryClientProvider>
    ));

    expect(getByText('Research agent')).toBeTruthy();
    const avatar = container.querySelector('[data-agent-portrait]');
    expect(avatar?.getAttribute('data-slot')).toBe('avatar');
    expect(avatar?.textContent).toBe('R');
    // UserIcon's stock robot is an svg in the avatar; the initial is text.
    expect(avatar?.querySelector('svg')).toBeNull();
  });
});
