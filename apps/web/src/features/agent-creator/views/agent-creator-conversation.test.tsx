import type { CreateTeamAgent, TeamAgent } from '@service-auth/team-agents';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { AgentFaceAvatar } from '../components/agent-face-avatar';
import {
  type AgentCreatorCapabilities,
  createAgentCreator,
} from '../primitives/create-agent-creator';
import { AgentCreatorConversation } from './agent-creator-conversation';
import type { AgentCreatorModel } from './shared/creator-form';
import { CreatorMessage } from './shared/creator-message';

const initialOf = (name: string) => name.trim()[0]?.toUpperCase() ?? 'A';

const ADA: TeamAgent = {
  userId: 'macro|ada@agents.macro.invalid',
  teamId: 'team-1',
  name: 'Ada',
  jobDescription: '',
  personality: '',
  computerId: 'comp-1',
  status: 'provisioning',
  createdAt: '2026-12-08T00:00:00Z',
};

function makeModel(overrides: Partial<AgentCreatorCapabilities> = {}) {
  const creator = createAgentCreator({
    teamId: 'team-1',
    computerOnSale: () => true,
    computerKnown: () => true,
    initial: {
      name: '',
      face: { kind: 'portrait', look: { colour: 'blue', background: 'waves' } },
      role: '',
      personality: '',
    },
    storeFace: async () => 'https://example.com/face.png',
    create: async (_request: CreateTeamAgent) => ADA,
    openAgent: async () => true,
    ...overrides,
  });

  const model: AgentCreatorModel = {
    creator,
    computer: () => ({ kind: 'none' }),
    initialOf,
  };

  return { creator, model };
}

afterEach(cleanup);

describe('AgentCreatorConversation dismissal', () => {
  it('renders a visible Close button and Cancel button that dismiss the creator', () => {
    const onDismiss = vi.fn();
    render(() => {
      const { model } = makeModel();
      return (
        <AgentCreatorConversation
          model={model}
          name="New agent"
          face={<AgentFaceAvatar face={model.creator.state.face} initial="N" />}
          onDismiss={onDismiss}
        />
      );
    });

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(onDismiss).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onDismiss).toHaveBeenCalledTimes(2);
  });

  it('dismisses on Escape when active and no blocking overlay is open', () => {
    const onDismiss = vi.fn();
    const [active, setActive] = createSignal(true);
    render(() => {
      const { model } = makeModel();
      return (
        <AgentCreatorConversation
          model={model}
          name="New agent"
          face={<AgentFaceAvatar face={model.creator.state.face} initial="N" />}
          onDismiss={onDismiss}
          isActive={active}
        />
      );
    });

    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onDismiss).toHaveBeenCalledTimes(1);

    setActive(false);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onDismiss).toHaveBeenCalledTimes(1);

    setActive(true);
    const blockingOverlays: HTMLElement[] = [
      Object.assign(document.createElement('div'), {}),
      Object.assign(document.createElement('div'), {}),
      Object.assign(document.createElement('div'), {}),
      Object.assign(document.createElement('div'), {}),
      document.createElement('dialog'),
      document.createElement('aside'),
    ];
    blockingOverlays[0]!.setAttribute('role', 'dialog');
    blockingOverlays[0]!.setAttribute('data-expanded', '');
    blockingOverlays[1]!.setAttribute('role', 'dialog');
    blockingOverlays[1]!.setAttribute('data-open', '');
    blockingOverlays[2]!.setAttribute('data-corvu-drawer-content', '');
    blockingOverlays[2]!.setAttribute('data-open', '');
    blockingOverlays[3]!.setAttribute('aria-modal', 'true');
    blockingOverlays[4]!.setAttribute('open', '');
    blockingOverlays[5]!.setAttribute('data-teammate-sidebar', '');

    for (const overlay of blockingOverlays) {
      document.body.appendChild(overlay);
      try {
        fireEvent.keyDown(document, { key: 'Escape' });
        expect(onDismiss).toHaveBeenCalledTimes(1);
      } finally {
        overlay.remove();
      }
    }

    // A docked or inert teammate sidebar does not block Escape.
    const dockedSidebar = document.createElement('aside');
    dockedSidebar.setAttribute('data-teammate-sidebar', '');
    dockedSidebar.setAttribute('data-docked', '');
    const inertSidebar = document.createElement('aside');
    inertSidebar.setAttribute('data-teammate-sidebar', '');
    inertSidebar.setAttribute('inert', '');
    document.body.append(dockedSidebar, inertSidebar);
    try {
      fireEvent.keyDown(document, { key: 'Escape' });
      expect(onDismiss).toHaveBeenCalledTimes(2);
    } finally {
      dockedSidebar.remove();
      inertSidebar.remove();
    }
  });

  it('dismisses on outside backdrop click without firing on inside clicks, scrollbars, non-primary buttons, or open overlays', () => {
    const onDismiss = vi.fn();
    const { container } = render(() => {
      const { model } = makeModel();
      return (
        <AgentCreatorConversation
          model={model}
          name="New agent"
          face={<AgentFaceAvatar face={model.creator.state.face} initial="N" />}
          onDismiss={onDismiss}
        />
      );
    });

    const backdrop = container.querySelector<HTMLElement>(
      '[data-agent-creator-backdrop]'
    );
    const surface = container.querySelector('[data-agent-creator-surface]');
    expect(backdrop).not.toBeNull();
    expect(surface).not.toBeNull();

    Object.defineProperty(backdrop!, 'clientWidth', {
      configurable: true,
      value: 800,
    });
    Object.defineProperty(backdrop!, 'clientHeight', {
      configurable: true,
      value: 600,
    });
    backdrop!.getBoundingClientRect = () => ({
      left: 100,
      top: 50,
      right: 915,
      bottom: 665,
      width: 815,
      height: 615,
      x: 100,
      y: 50,
      toJSON: () => ({}),
    });

    const pointerDown = (
      target: Element,
      init: { button: number; clientX: number; clientY: number }
    ) => {
      fireEvent(
        target,
        new MouseEvent('pointerdown', { bubbles: true, ...init })
      );
    };

    // Clicking inside the surface never dismisses.
    pointerDown(surface!, { button: 0, clientX: 300, clientY: 300 });
    fireEvent.click(surface!, { button: 0, clientX: 300, clientY: 300 });
    expect(onDismiss).not.toHaveBeenCalled();

    // Dragging from inside the surface and releasing on the backdrop never dismisses.
    pointerDown(surface!, { button: 0, clientX: 300, clientY: 300 });
    fireEvent.click(backdrop!, { button: 0, clientX: 120, clientY: 70 });
    expect(onDismiss).not.toHaveBeenCalled();

    // Right-click and middle-click on the backdrop never dismiss.
    pointerDown(backdrop!, { button: 2, clientX: 120, clientY: 70 });
    fireEvent.click(backdrop!, { button: 2, clientX: 120, clientY: 70 });
    pointerDown(backdrop!, { button: 1, clientX: 120, clientY: 70 });
    fireEvent.click(backdrop!, { button: 1, clientX: 120, clientY: 70 });
    expect(onDismiss).not.toHaveBeenCalled();

    // Clicking on the vertical scrollbar (x >= clientWidth) or horizontal scrollbar (y >= clientHeight) never dismisses.
    pointerDown(backdrop!, { button: 0, clientX: 905, clientY: 200 });
    fireEvent.click(backdrop!, { button: 0, clientX: 905, clientY: 200 });
    pointerDown(backdrop!, { button: 0, clientX: 200, clientY: 655 });
    fireEvent.click(backdrop!, { button: 0, clientX: 200, clientY: 655 });
    expect(onDismiss).not.toHaveBeenCalled();

    // Backdrop click while an overlay (e.g. narrow teammate sidebar or Corvu drawer) is open never dismisses.
    const drawer = document.createElement('div');
    drawer.setAttribute('data-corvu-drawer-content', '');
    drawer.setAttribute('data-open', '');
    document.body.appendChild(drawer);
    try {
      pointerDown(backdrop!, { button: 0, clientX: 120, clientY: 70 });
      fireEvent.click(backdrop!, { button: 0, clientX: 120, clientY: 70 });
      expect(onDismiss).not.toHaveBeenCalled();
    } finally {
      drawer.remove();
    }

    // Primary click directly inside the backdrop client area dismisses.
    pointerDown(backdrop!, { button: 0, clientX: 120, clientY: 70 });
    fireEvent.click(backdrop!, { button: 0, clientX: 120, clientY: 70 });
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it('blocks dismissal while adding is in flight and re-enables it if creation fails', async () => {
    const onDismiss = vi.fn();
    let rejectCreate: ((error: Error) => void) | undefined;
    let capturedCreator: ReturnType<typeof createAgentCreator> | undefined;

    const { container } = render(() => {
      const { creator, model } = makeModel({
        create: () =>
          new Promise<TeamAgent>((_resolve, reject) => {
            rejectCreate = reject;
          }),
      });
      capturedCreator = creator;
      return (
        <AgentCreatorConversation
          model={model}
          name="Ada"
          face={<AgentFaceAvatar face={model.creator.state.face} initial="A" />}
          onDismiss={onDismiss}
        />
      );
    });

    capturedCreator!.setName('Ada');
    while (capturedCreator!.state.step !== 'confirm') {
      const before = capturedCreator!.state.step;
      capturedCreator!.next();
      await waitFor(() => expect(capturedCreator!.state.step).not.toBe(before));
    }

    const addPromise = capturedCreator!.add();
    await waitFor(() => expect(capturedCreator!.state.add.kind).toBe('adding'));

    const closeButton = screen.getByRole('button', { name: 'Close' });
    expect((closeButton as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(closeButton);
    fireEvent.keyDown(document, { key: 'Escape' });
    const backdrop = container.querySelector('[data-agent-creator-backdrop]')!;
    fireEvent.pointerDown(backdrop);
    fireEvent.click(backdrop);
    expect(onDismiss).not.toHaveBeenCalled();

    rejectCreate?.(new Error('network error'));
    await addPromise;

    await waitFor(() =>
      expect((closeButton as HTMLButtonElement).disabled).toBe(false)
    );
    fireEvent.click(closeButton);
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it('resets cleanly when dismissed and reopened with a fresh draft', () => {
    const [open, setOpen] = createSignal(true);
    const [session, setSession] = createSignal(1);

    render(() => (
      <div>
        <button
          type="button"
          onClick={() => {
            setSession((count) => count + 1);
            setOpen(true);
          }}
        >
          Reopen creator
        </button>
        <Show when={open() ? session() : undefined} keyed>
          {(_session) => {
            const { model } = makeModel();
            return (
              <AgentCreatorConversation
                model={model}
                name={model.creator.state.name.trim() || 'New agent'}
                face={
                  <AgentFaceAvatar
                    face={model.creator.state.face}
                    initial="N"
                  />
                }
                onDismiss={() => setOpen(false)}
              />
            );
          }}
        </Show>
      </div>
    ));

    const firstInput = screen.getByPlaceholderText(
      'Macronaught'
    ) as HTMLInputElement;
    fireEvent.input(firstInput, { target: { value: 'Temporary' } });
    expect(firstInput.value).toBe('Temporary');

    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    expect(screen.queryByPlaceholderText('Macronaught')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Reopen creator' }));
    const reopenedInput = screen.getByPlaceholderText(
      'Macronaught'
    ) as HTMLInputElement;
    expect(reopenedInput.value).toBe('');

    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByPlaceholderText('Macronaught')).toBeNull();
  });
});

describe('CreatorMessage Escape dismissal', () => {
  it('dismisses on Escape when active and ignores Escape while overlays are open', () => {
    const onDismiss = vi.fn();
    const [active, setActive] = createSignal(true);

    render(() => (
      <CreatorMessage onDismiss={onDismiss} isActive={active}>
        <span>Only team owners and admins can invite agents.</span>
      </CreatorMessage>
    ));

    const narrowSidebar = document.createElement('aside');
    narrowSidebar.setAttribute('data-teammate-sidebar', '');
    document.body.appendChild(narrowSidebar);
    try {
      fireEvent.keyDown(document, { key: 'Escape' });
      expect(onDismiss).not.toHaveBeenCalled();
    } finally {
      narrowSidebar.remove();
    }

    const corvuDrawer = document.createElement('div');
    corvuDrawer.setAttribute('data-corvu-drawer-content', '');
    corvuDrawer.setAttribute('data-open', '');
    document.body.appendChild(corvuDrawer);
    try {
      fireEvent.keyDown(document, { key: 'Escape' });
      expect(onDismiss).not.toHaveBeenCalled();
    } finally {
      corvuDrawer.remove();
    }

    setActive(false);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onDismiss).not.toHaveBeenCalled();

    setActive(true);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
