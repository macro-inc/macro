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
    const dialog = document.createElement('div');
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('data-expanded', '');
    document.body.appendChild(dialog);
    try {
      fireEvent.keyDown(document, { key: 'Escape' });
      expect(onDismiss).toHaveBeenCalledTimes(1);
    } finally {
      dialog.remove();
    }
  });

  it('dismisses on outside backdrop click without firing on inside clicks or drag-out', () => {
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

    const backdrop = container.querySelector('[data-agent-creator-backdrop]');
    const surface = container.querySelector('[data-agent-creator-surface]');
    expect(backdrop).not.toBeNull();
    expect(surface).not.toBeNull();

    // Clicking inside the surface never dismisses.
    fireEvent.pointerDown(surface!);
    fireEvent.click(surface!);
    expect(onDismiss).not.toHaveBeenCalled();

    // Dragging from inside the surface and releasing on the backdrop never dismisses.
    fireEvent.pointerDown(surface!);
    fireEvent.click(backdrop!);
    expect(onDismiss).not.toHaveBeenCalled();

    // Clicking directly on the backdrop dismisses.
    fireEvent.pointerDown(backdrop!);
    fireEvent.click(backdrop!);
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
