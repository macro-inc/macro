import { untranslatableSoupList } from '@queries/soup/graphql/untranslatable';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { afterEach, expect, it, vi } from 'vitest';
import {
  RECENT_CHATS_ARGS,
  RecentSessionsSection,
} from './home-recent-sessions';

const soup = vi.hoisted(() => ({
  options: [] as unknown[],
}));
const navigation = vi.hoisted(() => ({
  replace: vi.fn(),
  openWithSplit: vi.fn(),
}));

vi.mock('@app/signal/splitLayout', () => ({
  globalSplitManager: () => ({ openWithSplit: navigation.openWithSplit }),
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanel: () => ({ handle: { replace: navigation.replace } }),
}));
vi.mock('@core/component/AI/util/storage', () => ({
  getChatStoredModel: () => undefined,
}));
vi.mock('@core/component/EntityIcon', () => ({
  EntityIcon: () => <svg data-entity-type="chat" />,
}));
vi.mock('@queries/soup/items', () => ({
  QUICK_ACCESS_FEED_OPTIONS: { ignoresNotifications: true },
  useSoupAstItemsQuery: (_args: unknown, options?: () => unknown) => {
    soup.options.push(options?.());
    return {
      data: {
        entities: [
          {
            type: 'chat',
            id: 'gpt-chat',
            name: 'GPT conversation',
            model: 'openai/gpt-5.5',
          },
          {
            type: 'chat',
            id: 'claude-chat',
            name: 'Claude conversation',
            model: 'anthropic/claude-sonnet-5',
          },
          { type: 'chat', id: 'unknown-chat', name: 'Unknown conversation' },
        ],
      },
    };
  },
}));

afterEach(() => {
  cleanup();
  soup.options.length = 0;
  vi.clearAllMocks();
});

it('uses saved providers for recent chats without requiring a local draft', () => {
  render(() => <RecentSessionsSection />);
  expect(
    screen
      .getByRole('button', { name: 'GPT conversation' })
      .querySelector('[data-ai-provider="openai"] svg')
  ).not.toBeNull();
  expect(
    screen
      .getByRole('button', { name: 'Claude conversation' })
      .querySelector('[data-ai-provider="anthropic"] svg')
  ).not.toBeNull();
  expect(
    screen
      .getByRole('button', { name: 'Unknown conversation' })
      .querySelector('[data-entity-type="chat"]')
  ).not.toBeNull();
});

it('keeps normal clicks in the source split and opens Shift-clicks in a new split', () => {
  render(() => <RecentSessionsSection />);
  const button = screen.getByRole('button', { name: 'GPT conversation' });
  fireEvent.click(button);
  expect(navigation.replace).toHaveBeenCalledWith({
    next: { type: 'chat', id: 'gpt-chat' },
  });
  expect(navigation.openWithSplit).not.toHaveBeenCalled();
  navigation.replace.mockClear();

  fireEvent.click(button, { shiftKey: true });
  expect(navigation.replace).not.toHaveBeenCalled();
  expect(navigation.openWithSplit).toHaveBeenCalledWith(
    { type: 'chat', id: 'gpt-chat' },
    { activate: true, preferNewSplit: true }
  );
});

it('reads recent chats over GraphQL, not the REST soup list', () => {
  expect(untranslatableSoupList(RECENT_CHATS_ARGS)).toBeUndefined();
});

it('reads recent chats without notifications, which it never shows', () => {
  render(() => <RecentSessionsSection />);
  expect(soup.options).toEqual([{ ignoresNotifications: true }]);
});
