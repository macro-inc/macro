import { cleanup, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import type { JSX } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HomeChatStart } from './HomeChatStart';

type ChildrenProps = { children?: JSX.Element };

const mocks = vi.hoisted(() => ({
  asideCollapsed: false,
  asideOverlay: false,
  listSuggestions: vi.fn(),
}));

vi.mock('@app/components/view-shell', () => ({
  useViewShell: () => ({
    aside: {
      isCollapsed: () => mocks.asideCollapsed,
      isOverlay: () => mocks.asideOverlay,
    },
  }),
  ViewShell: {
    TopBar: (props: ChildrenProps) => (
      <div data-testid="home-topbar">{props.children}</div>
    ),
  },
  ViewSidebar: {
    Title: (props: ChildrenProps) => <span>{props.children}</span>,
  },
}));
vi.mock('@channel/DebugSuspense', () => ({
  DebugSuspense: (props: ChildrenProps) => props.children,
}));
// Everyone with suggestions on: Home still reads none of them.
vi.mock('@app/features/suggestions/use-suggestions-flag', () => ({
  useSuggestionsFlag: () => () => true,
}));
vi.mock('@service-scheduled-action/client', () => ({
  scheduledActionClient: { listSuggestions: mocks.listSuggestions },
}));
vi.mock('@core/component/AI/component/DragDrop', () => ({
  DragDropWrapper: (props: ChildrenProps & { class?: string }) => (
    <div data-testid="home-composer-frame" class={props.class}>
      {props.children}
    </div>
  ),
}));
vi.mock('@core/component/AI/context', () => ({
  ChatInputProvider: (props: ChildrenProps) => props.children,
}));
vi.mock('../home-agent-composer', () => ({
  HomeAgentComposer: () => <div data-testid="home-agent-composer" />,
}));

beforeEach(() => {
  mocks.asideCollapsed = false;
  mocks.asideOverlay = false;
  mocks.listSuggestions.mockReset();
});
afterEach(cleanup);

function renderHome(client = new QueryClient()) {
  return render(() => (
    <QueryClientProvider client={client}>
      <HomeChatStart />
    </QueryClientProvider>
  ));
}

describe('Home agent composer alignment', () => {
  it('matches the Agents new-conversation topbar and padding when the list is open', () => {
    renderHome();
    const grid = document.querySelector('[data-home-composer-align="agents"]');
    expect(grid).toBeTruthy();
    expect(grid?.className).toContain('pt-6');
    expect(grid?.className).toContain('pb-16');
    expect(
      document.querySelector('[data-home-composer-topbar-align]')
    ).toBeTruthy();
    expect(document.querySelector('[data-testid="home-topbar"]')).toBeNull();
  });

  it('uses the real Home topbar instead of a spacer when the list is collapsed', () => {
    mocks.asideCollapsed = true;
    renderHome();
    expect(document.querySelector('[data-testid="home-topbar"]')).toBeTruthy();
    expect(
      document.querySelector('[data-home-composer-topbar-align]')
    ).toBeNull();
    expect(
      document.querySelector('[data-home-composer-align="agents"]')
    ).toBeTruthy();
  });
});

/** Lets any lazily loaded section below the composer load and render. */
async function settleLazySections() {
  await vi.dynamicImportSettled();
  await new Promise((resolve) => setTimeout(resolve, 0));
}

describe('Home below the composer', () => {
  it('shows only the composer, with no Today strip or top priorities', async () => {
    renderHome();
    await settleLazySections();

    expect(screen.getByTestId('home-agent-composer')).toBeTruthy();
    expect(screen.queryByText('Today')).toBeNull();
    expect(screen.queryByText('Your top priorities')).toBeNull();
    expect(screen.queryByRole('button', { name: /For you/ })).toBeNull();
  });

  it('reads no suggestions or calendar for the space below the composer', async () => {
    const client = new QueryClient();
    renderHome(client);
    await settleLazySections();

    expect(mocks.listSuggestions).not.toHaveBeenCalled();
    expect(client.getQueryCache().getAll()).toEqual([]);
  });
});
