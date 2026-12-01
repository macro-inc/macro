import {
  agentSettingsRequest,
  consumeAgentSettingsRequest,
} from '@app/features/settings/agentSettingsState';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { nextAgentPortrait } from '../../core/agent-portrait';
import { NewAgentDialog } from './new-agent-dialog';

type TestHarness = {
  id: string;
  name: string;
  connected: boolean;
  shared_team_ids: string[];
  allow_permission_bypass: boolean;
};

const state = vi.hoisted(() => {
  const harnesses: TestHarness[] = [];
  const team: { id: string } | undefined = undefined;
  return {
    create: vi.fn(),
    toastSuccess: vi.fn(),
    toastFailure: vi.fn(),
    cursor: false,
    harnesses,
    team: team as { id: string } | undefined,
  };
});

vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: state.toastSuccess, failure: state.toastFailure },
}));
vi.mock('@queries/agents/agents', () => ({
  useCreateAgentMutation: () => ({
    mutateAsync: state.create,
    isPending: false,
  }),
}));
vi.mock('@queries/agents/avatar', () => ({
  useUploadAgentAvatarMutation: () => ({
    mutateAsync: vi.fn(),
    isPending: false,
  }),
}));
vi.mock('@queries/agents/models', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/agents/models')>()),
  useAgentModelsQuery: () => ({
    isSuccess: true,
    data: {
      status: 'available',
      models: [{ id: 'small', name: 'Small' }],
      currentModel: 'small',
    },
  }),
}));
vi.mock('@queries/auth/cursor-api-key', () => ({
  useCursorApiKeyStatusQuery: () => ({
    isSuccess: true,
    get data() {
      return { registered: state.cursor };
    },
  }),
}));
vi.mock('@queries/harnesses/harnesses', () => ({
  useRunnableHarnessesQuery: () => ({
    isSuccess: true,
    get data() {
      return state.harnesses;
    },
  }),
}));
vi.mock('@queries/team/teams', () => ({
  useCurrentTeamQuery: () => ({
    isSuccess: true,
    get data() {
      return state.team ? { team: state.team } : undefined;
    },
  }),
}));
vi.mock('@app/features/settings/components/instructions-editor', () => ({
  AgentInstructionsEditor: (props: {
    markdown: string;
    label?: string;
    onChange: (markdown: string) => void;
  }) => (
    <textarea
      aria-label={props.label}
      aria-multiline="true"
      role="textbox"
      value={props.markdown}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  ),
}));

let motionStyles: HTMLStyleElement;
beforeEach(() => {
  motionStyles = document.createElement('style');
  motionStyles.textContent =
    '[role="menu"] { animation-name: none; transition-duration: 0s; }';
  document.head.append(motionStyles);
  vi.stubGlobal('scrollTo', vi.fn());
  state.cursor = false;
  state.harnesses = [];
  state.team = undefined;
  state.create.mockReset();
  state.toastSuccess.mockReset();
  state.toastFailure.mockReset();
});
afterEach(() => {
  cleanup();
  motionStyles.remove();
  vi.unstubAllGlobals();
  const pending = agentSettingsRequest();
  if (pending) consumeAgentSettingsRequest(pending.id);
});

function renderDialog() {
  const onClose = vi.fn();
  const onOpenEditor = vi.fn();
  const onCreated = vi.fn();
  render(() => (
    <NewAgentDialog
      initialPortrait={nextAgentPortrait(1)}
      onClose={onClose}
      onOpenEditor={onOpenEditor}
      onCreated={onCreated}
    />
  ));
  return { onClose, onOpenEditor, onCreated };
}

const nameField = () => screen.getByRole('textbox', { name: 'Name' });
const whatItDoes = () => screen.getByRole('textbox', { name: 'What it does' });
const createButton = () => screen.getByRole('button', { name: 'Create agent' });
const banner = () =>
  document.querySelector<SVGElement>('[data-new-agent-banner]');

async function openMenu(row: string) {
  fireEvent.keyDown(screen.getByRole('button', { name: row }), {
    key: 'Enter',
  });
  await screen.findByRole('menu');
}

describe('NewAgentDialog', () => {
  it('creates an agent with the editor’s untouched defaults', async () => {
    const created = { bot: { id: 'new-bot' }, harness: 'in-memory' };
    state.create.mockResolvedValue(created);
    const { onClose, onCreated } = renderDialog();

    expect(createButton()).toHaveProperty('disabled', true);
    fireEvent.input(nameField(), { target: { value: 'Release Writer' } });
    expect(
      document.querySelector('[data-new-agent-mention]')?.textContent
    ).toBe('@release-writer');
    fireEvent.input(whatItDoes(), {
      target: { value: 'Write the release notes.' },
    });
    fireEvent.click(createButton());

    await waitFor(() => expect(onCreated).toHaveBeenCalled());
    expect(state.create).toHaveBeenCalledWith({
      avatarUrl: undefined,
      channelIds: [],
      channelScope: 'all',
      defaultModel: 'small',
      handle: 'release-writer',
      harness: 'in-memory',
      harnessId: undefined,
      name: 'Release Writer',
      instructions: 'Write the release notes.',
      mcp: { scope: 'owner_connections' },
      teamId: undefined,
      autoAcceptPermissions: true,
      isCoding: false,
    });
    expect(state.toastSuccess).toHaveBeenCalledWith('Agent created');
    expect(onClose).toHaveBeenCalled();
    // The look on show when it was made travels with the new agent.
    expect(onCreated).toHaveBeenCalledWith(created, {
      colour: 'teal',
      background: 'waves',
    });
  });

  it('paints a picked colour and background on the banner and the face', () => {
    const created = { bot: { id: 'new-bot' }, harness: 'in-memory' };
    state.create.mockResolvedValue(created);
    renderDialog();

    expect(banner()?.getAttribute('data-portrait-palette')).toBe('teal');
    fireEvent.click(screen.getByRole('button', { name: 'Rose' }));
    fireEvent.click(screen.getByRole('radio', { name: 'Orbit' }));

    expect(banner()?.getAttribute('data-portrait-palette')).toBe('rose');
    expect(banner()?.getAttribute('data-portrait-background')).toBe('orbit');
    const face = document.querySelector(
      '[data-new-agent-dialog] svg[viewBox="0 0 40 40"]'
    );
    expect(face?.getAttribute('data-portrait-palette')).toBe('rose');
    expect(face?.getAttribute('data-portrait-background')).toBe('orbit');
    expect(
      screen.getByRole('button', { name: 'Rose' }).getAttribute('aria-pressed')
    ).toBe('true');
    expect(
      screen.getByRole('button', { name: 'Teal' }).getAttribute('aria-pressed')
    ).toBe('false');
  });

  it('keeps the dialog and what was typed when creating fails', async () => {
    state.create.mockRejectedValue(new Error('nope'));
    const { onClose, onCreated } = renderDialog();

    fireEvent.input(nameField(), { target: { value: 'Scout' } });
    fireEvent.click(createButton());

    await waitFor(() =>
      expect(state.toastFailure).toHaveBeenCalledWith('Failed to create agent')
    );
    expect(onClose).not.toHaveBeenCalled();
    expect(onCreated).not.toHaveBeenCalled();
    expect(nameField()).toHaveProperty('value', 'Scout');
  });

  it('moves Enter in the name to the instructions while they are empty', () => {
    renderDialog();

    fireEvent.input(nameField(), { target: { value: 'Scout' } });
    fireEvent.keyDown(nameField(), { key: 'Enter' });

    expect(state.create).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(whatItDoes());
  });

  it('offers only runtimes that are set up, and the team only with a team', async () => {
    renderDialog();

    await openMenu('Runs');
    expect(
      screen
        .getByRole('menuitem', { name: /^In Cursor/ })
        .getAttribute('aria-disabled')
    ).toBe('true');
    expect(
      screen
        .getByRole('menuitem', { name: /^On your machine/ })
        .getAttribute('aria-disabled')
    ).toBe('true');
    expect(
      screen
        .getByRole('menuitem', { name: 'In Macro' })
        .getAttribute('aria-disabled')
    ).toBeNull();
    fireEvent.keyDown(screen.getByRole('menu'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());

    await openMenu('Who can use it');
    expect(
      screen
        .getByRole('menuitem', { name: /^Team/ })
        .getAttribute('aria-disabled')
    ).toBe('true');
  });

  it('creates a team agent on a paired machine when both are chosen', async () => {
    state.team = { id: 'team-1' };
    state.harnesses = [
      {
        id: 'machine-1',
        name: 'Mac',
        connected: true,
        shared_team_ids: [],
        allow_permission_bypass: true,
      },
    ];
    state.create.mockResolvedValue({
      bot: { id: 'new-bot' },
      harness: 'macrod',
    });
    renderDialog();
    fireEvent.input(nameField(), { target: { value: 'Coder' } });

    await openMenu('Runs');
    fireEvent.keyDown(
      screen.getByRole('menuitem', { name: 'On your machine' }),
      { key: 'Enter' }
    );
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    await openMenu('Who can use it');
    fireEvent.keyDown(screen.getByRole('menuitem', { name: 'Team' }), {
      key: 'Enter',
    });
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    fireEvent.click(createButton());

    await waitFor(() => expect(state.create).toHaveBeenCalled());
    expect(state.create.mock.calls[0][0]).toMatchObject({
      harness: 'macrod',
      harnessId: 'machine-1',
      teamId: 'team-1',
      autoAcceptPermissions: false,
      isCoding: true,
    });
  });

  it('hands the draft to the full editor from Advanced', () => {
    const { onOpenEditor } = renderDialog();

    fireEvent.input(nameField(), { target: { value: 'Scout' } });
    fireEvent.input(whatItDoes(), { target: { value: 'Look things up.' } });
    fireEvent.click(screen.getByRole('button', { name: 'Advanced' }));

    expect(onOpenEditor).toHaveBeenCalled();
    expect(agentSettingsRequest()).toMatchObject({
      type: 'create',
      harnessId: 'in-memory',
      draft: {
        name: 'Scout',
        instructions: 'Look things up.',
        share: 'Private',
        apps: 'owner_connections',
      },
    });
  });
});
