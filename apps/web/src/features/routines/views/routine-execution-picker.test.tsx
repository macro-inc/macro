import { Model } from '@core/component/AI/constant/model';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { type ComponentProps, createResource, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  buildAgentRoster,
  type PersistedAgentLike,
} from '../../agents-view/core/roster';
import { UnifiedModelSelector } from '../../agents-view/model-selector';
import { createComposerModels } from '../../agents-view/queries/composer-models';
import type { RoutineTarget } from '../core/routine-target';
import { RoutineExecutionPicker } from '../routine-execution-picker';
import {
  RoutineExecutionPickerBoundary,
  RoutineExecutionPickerView,
} from './routine-execution-picker';

const host = vi.hoisted(() => ({
  layout: {},
  openSettings: vi.fn(),
  openAgentsPage: vi.fn(),
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user',
}));
vi.mock('@components/app/split-layout/layout', () => ({
  useSplitLayout: () => host.layout,
}));
vi.mock('@core/constant/SettingsState', () => ({
  useSettingsState: () => ({ openSettings: host.openSettings }),
}));
vi.mock('../../agents-view/primitives/open-page', () => ({
  openAgentsPage: host.openAgentsPage,
}));
vi.mock('../../agents-view/queries/agent-roster-source', () => ({
  createAgentRosterSource: () => ({
    roster,
    loading: () => false,
    error: () => false,
    availabilityLoading: () => false,
  }),
}));

// Exercise the unified selector, runtime model adapter, and Kobalte menus.
// Replace discovery and host actions, with no Block or New Chat context.
type Catalog = {
  status: 'pending' | 'error' | 'success';
  models: { id: string; name: string }[];
};
const [catalogs, setCatalogs] = createSignal<Record<string, Catalog>>({});
vi.mock('@queries/agents/capabilities', () => ({
  useAgentCapabilitiesQuery: () => ({ isSuccess: false }),
}));
vi.mock('@queries/agents/models', () => ({
  useAgentModelsQuery: (
    target: () => { harness: string; harnessId?: string },
    enabled: () => boolean
  ) => {
    const current = () => {
      if (!enabled()) return undefined;
      const next = target();
      return catalogs()[next.harnessId ?? next.harness];
    };
    return {
      get isSuccess() {
        return current()?.status === 'success';
      },
      get isPending() {
        return current()?.status === 'pending';
      },
      get isError() {
        return current()?.status === 'error';
      },
      get data() {
        if (current()?.status !== 'success')
          throw new Error('Read a pending catalog');
        return { status: 'available', models: current()?.models ?? [] };
      },
    };
  },
}));

const managedId = '12345678-1234-1234-1234-123456789abc';
const externalId = '12345678-1234-1234-1234-123456789def';
const missingId = '12345678-1234-1234-1234-123456789000';
const managed: PersistedAgentLike = {
  bot: { id: managedId, name: 'Researcher', handle: 'researcher' },
  harness: 'in-memory',
  default_model: 'chat-model',
};
const external: PersistedAgentLike = {
  bot: { id: externalId, name: 'Local worker', handle: 'worker' },
  harness: 'macrod',
  harness_id: 'workstation',
  default_model: 'local-default',
};
function roster(connected = true) {
  return buildAgentRoster({
    agents: [managed, external],
    runtimes: [{ id: 'workstation', name: 'Workstation', connected }],
    cursorConnected: false,
    cursorNeedsConnection: true,
  });
}

type ViewProps = ComponentProps<typeof RoutineExecutionPickerView>;
function mount(target: RoutineTarget, overrides: Partial<ViewProps> = {}) {
  const [selection, setSelection] = createSignal(target);
  const onChange = vi.fn((value: RoutineTarget) => setSelection(value));
  const onConnect = vi.fn();
  const onCreate = vi.fn();
  render(() => (
    <>
      <textarea aria-label="Routine prompt" />
      <RoutineExecutionPickerBoundary target={selection()}>
        <RoutineExecutionPickerView
          target={selection()}
          onChange={onChange}
          roster={roster()}
          rosterLoading={false}
          rosterError={false}
          availabilityLoading={false}
          createModels={createComposerModels}
          onConnect={onConnect}
          onCreate={onCreate}
          {...overrides}
        />
      </RoutineExecutionPickerBoundary>
    </>
  ));
  return { selection, onChange, onConnect, onCreate };
}
function openPicker() {
  const trigger = screen.getByRole('button', {
    name: 'Choose an agent or model',
  });
  trigger.focus();
  fireEvent.click(trigger);
  return trigger;
}
function openSelection() {
  const trigger = openPicker();
  const card = screen.getByRole('dialog');
  fireEvent.click(within(card).getAllByRole('button')[0]);
  return trigger;
}
function openAgents() {
  const trigger = openSelection();
  fireEvent.click(screen.getByRole('button', { name: 'See all' }));
  return trigger;
}
async function expectClosed(trigger: HTMLElement) {
  await Promise.resolve();
  if (trigger.getAttribute('aria-expanded') === 'true') {
    fireEvent.keyDown(document, { key: 'Escape' });
  }
  if (trigger.getAttribute('aria-expanded') === 'true') {
    fireEvent.keyDown(document, { key: 'Escape' });
  }
  await waitFor(() =>
    expect(trigger.getAttribute('aria-expanded')).toBe('false')
  );
  // The card remains the focus target when a choice returns to it.
  expect(document.activeElement?.tagName).toBe('BUTTON');
}
function openModels(name: string, currentModel: string) {
  const trigger = openAgents();
  fireEvent.click(screen.getByRole('button', { name: new RegExp(`^${name}`) }));
  fireEvent.click(screen.getByRole('button', { name: currentModel }));
  return { trigger, menu: within(screen.getByRole('dialog')) };
}

let styles: HTMLStyleElement;
beforeEach(() => {
  vi.clearAllMocks();
  setCatalogs({
    'in-memory': {
      status: 'success',
      models: [
        { id: 'chat-model', name: 'Chat model' },
        { id: 'other-model', name: 'Other model' },
      ],
    },
    workstation: {
      status: 'success',
      models: [
        { id: 'local-default', name: 'Local default' },
        { id: 'vendor/custom-model', name: 'Custom model' },
      ],
    },
  });
  styles = document.createElement('style');
  styles.textContent =
    '[role="menu"] { animation-name: none; transition-duration: 0s; }';
  document.head.append(styles);
  vi.stubGlobal('scrollTo', vi.fn());
});
afterEach(() => {
  cleanup();
  styles.remove();
  vi.unstubAllGlobals();
});

describe('routine execution picker', () => {
  it('uses the host model label in the opened selector card', async () => {
    render(() => (
      <UnifiedModelSelector
        state={{
          model: 'runtime/opaque',
          models: [
            {
              id: 'runtime/opaque',
              label: 'Workspace model',
            },
          ],
          suggestedModels: [],
          onModel: () => {},
          onEffort: () => {},
          onSpeed: () => {},
        }}
      />
    ));
    const trigger = screen.getByRole('button', {
      name: 'Choose an agent or model',
    });
    expect(trigger.textContent).toContain('Workspace model');
    fireEvent.click(trigger);
    const card = await screen.findByRole('dialog');
    expect(
      within(card).getByRole('button', { name: 'Workspace model' })
    ).toBeTruthy();
  });
  it('selects Macro models and focuses the card before closing', async () => {
    const { selection } = mount({
      kind: 'agent',
      agentId: managedId,
      modelOverride: 'old',
    });
    expect(
      screen.getByRole('group', { name: 'Routine model or agent' })
    ).toBeTruthy();
    const trigger = openSelection();
    fireEvent.click(screen.getByRole('button', { name: 'More models' }));
    const item = screen.getByRole('button', { name: 'Other model' });
    item.focus();
    fireEvent.click(item);
    expect(selection()).toEqual({ kind: 'model', model: 'other-model' });
    await Promise.resolve();
    expect(document.activeElement).toBe(
      within(screen.getByRole('dialog')).getAllByRole('button')[0]
    );
    await expectClosed(trigger);
    expect(trigger.textContent).toMatch(/other model/i);
  });

  it.each(['Researcher', 'Local worker'])(
    'selects %s directly without inheriting the previous override',
    async (name) => {
      const { selection } = mount({
        kind: 'agent',
        agentId: externalId,
        modelOverride: 'old-model',
      });
      const trigger = openAgents();
      const agent = screen.getByRole('button', {
        name: new RegExp(`^${name}`),
      });
      agent.focus();
      fireEvent.click(agent);
      expect(selection()).toEqual({
        kind: 'agent',
        agentId: name === 'Researcher' ? managedId : externalId,
      });
      expect(trigger.textContent).toContain(name);
      await expectClosed(trigger);
    }
  );

  it.each([
    ['Researcher', managedId, 'Other model', 'other-model', 'Chat model'],
    [
      'Local worker',
      externalId,
      'Custom model',
      'vendor/custom-model',
      'Local default',
    ],
  ])(
    'selects runtime-specific nested models for %s',
    async (name, agentId, label, model, currentModel) => {
      const { selection } = mount({ kind: 'model', model: 'chat-model' });
      const { trigger, menu } = openModels(name, currentModel);
      const item = menu.getByRole('button', { name: label });
      item.focus();
      fireEvent.click(item);
      expect(selection()).toEqual({
        kind: 'agent',
        agentId,
        modelOverride: model,
      });
      expect(
        screen.queryByRole('button', { name: /^(Keep|Stop keeping) / })
      ).toBeNull();
      await expectClosed(trigger);
    }
  );

  it.each(['Enter', ' '])(
    'selects an agent default with %j, clearing an override',
    async (key) => {
      const { selection } = mount({
        kind: 'agent',
        agentId: externalId,
        modelOverride: 'old',
      });
      const user = userEvent.setup();
      const trigger = screen.getByRole('button', {
        name: 'Choose an agent or model',
      });
      await user.click(trigger);
      await user.click(
        within(screen.getByRole('dialog')).getAllByRole('button')[0]
      );
      await user.click(screen.getByRole('button', { name: 'See all' }));
      const row = screen.getByRole('button', { name: /^Researcher/ });
      row.focus();
      await user.keyboard(key === 'Enter' ? '{Enter}' : ' ');
      expect(selection()).toEqual({ kind: 'agent', agentId: managedId });
      await expectClosed(trigger);
    }
  );

  it('wires the production setup actions without a legacy block provider', async () => {
    const onChange = vi.fn();
    render(() => (
      <RoutineExecutionPicker
        target={{ kind: 'model', model: 'chat-model' }}
        onChange={onChange}
      />
    ));
    let trigger = openAgents();
    fireEvent.click(screen.getByRole('button', { name: /^Cursor/ }));
    expect(host.openSettings).toHaveBeenCalledWith('Harness');
    await expectClosed(trigger);
    trigger = openSelection();
    fireEvent.click(screen.getByRole('button', { name: 'New' }));
    expect(host.openAgentsPage).toHaveBeenCalledWith(host.layout, 'agents');
    await expectClosed(trigger);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('keeps a user choice when a late roster reveals the previously saved agent', async () => {
    const [loading, setLoading] = createSignal(true);
    const { selection, onChange } = mount(
      { kind: 'agent', agentId: managedId },
      {
        get roster() {
          return loading()
            ? roster().filter((agent) => agent.botId !== managedId)
            : roster();
        },
        get rosterLoading() {
          return loading();
        },
      }
    );
    const trigger = openSelection();
    fireEvent.click(screen.getByRole('button', { name: 'More models' }));
    fireEvent.click(screen.getByRole('button', { name: 'Other model' }));
    await expectClosed(trigger);
    setLoading(false);
    expect(selection()).toEqual({ kind: 'model', model: 'other-model' });
    expect(onChange).toHaveBeenCalledOnce();
  });

  it('Escape closes without selecting on each opening', async () => {
    const { onChange } = mount({ kind: 'model', model: 'chat-model' });
    for (let i = 0; i < 2; i++) {
      const trigger = openAgents();
      fireEvent.keyDown(document, { key: 'Escape' });
      await expectClosed(trigger);
    }
    expect(onChange).not.toHaveBeenCalled();
  });

  it('preserves a missing agent and override visibly instead of falling back to Macro', () => {
    const { selection, onChange } = mount({
      kind: 'agent',
      agentId: missingId,
      modelOverride: 'saved-model',
    });
    expect(screen.getByText(`Agent: ${missingId} · saved-model`)).toBeTruthy();
    expect(screen.getByRole('status').textContent).toContain(
      'missing or no longer accessible'
    );
    expect(selection()).toEqual({
      kind: 'agent',
      agentId: missingId,
      modelOverride: 'saved-model',
    });
    expect(onChange).not.toHaveBeenCalled();
  });

  it.each([
    { kind: 'model', model: 'retired-model' },
    { kind: 'agent', agentId: externalId, modelOverride: 'retired-model' },
  ] satisfies RoutineTarget[])(
    'keeps an unavailable model in the trigger with a warning: %j',
    (target) => {
      const { onChange } = mount(target);
      expect(
        screen.getByRole('button', { name: 'Choose an agent or model' })
          .textContent
      ).toContain('Retired Model');
      expect(screen.getByRole('status').textContent).toContain('retired-model');
      expect(screen.getByRole('status').textContent).toContain(
        'not available from this machine'
      );
      expect(onChange).not.toHaveBeenCalled();
    }
  );

  it('uses roster availability and existing setup callbacks without changing the draft', async () => {
    const { onChange, onConnect, onCreate } = mount(
      { kind: 'agent', agentId: externalId },
      { roster: roster(false) }
    );
    expect(screen.getByRole('status').textContent).toContain(
      'Its machine is disconnected'
    );
    let trigger = openAgents();
    // A disconnected macrod agent stays clickable: selecting it is the
    // reconnect path (opens Settings → Runtimes) rather than a dead row.
    const reconnect = screen.getByRole('button', { name: /^Local worker/ });
    expect(reconnect.getAttribute('aria-disabled')).not.toBe('true');
    expect(reconnect.textContent).toContain('Local worker');
    fireEvent.click(reconnect);
    expect(onConnect.mock.calls[0][0].harness).toBe('macrod');
    await expectClosed(trigger);
    trigger = openAgents();
    const connect = screen.getByRole('button', { name: /^Cursor/ });
    fireEvent.click(connect);
    expect(onConnect.mock.calls[1][0].harness).toBe('cursor');
    await expectClosed(trigger);
    trigger = openSelection();
    fireEvent.click(screen.getByRole('button', { name: 'New' }));
    expect(onCreate).toHaveBeenCalledOnce();
    await expectClosed(trigger);
    expect(onChange).not.toHaveBeenCalled();
  });

  it.each([{ rosterLoading: true }, { availabilityLoading: true }])(
    'does not rewrite saved choices or warn while roster status is %j',
    (status) => {
      // Still loading: the picker's own rows show it (#14127), with no warning.
      const { onChange } = mount({ kind: 'agent', agentId: managedId }, status);
      expect(screen.queryByRole('status')).toBeNull();
      expect(onChange).not.toHaveBeenCalled();
    }
  );

  it('says the roster failed without rewriting saved choices', () => {
    const { onChange } = mount(
      { kind: 'agent', agentId: managedId },
      { rosterError: true }
    );
    expect(screen.getByRole('status').textContent).toContain(
      'Could not load agents'
    );
    expect(onChange).not.toHaveBeenCalled();
  });

  it('does not read pending catalogs or replace a user choice when discovery resolves', async () => {
    setCatalogs({ 'in-memory': { status: 'pending', models: [] } });
    const { selection, onChange } = mount({
      kind: 'model',
      model: 'saved-model',
    });
    const prompt = screen.getByRole('textbox', { name: 'Routine prompt' });
    fireEvent.input(prompt, { target: { value: 'Keep writing' } });
    // Discovery in flight is not a warning (#14127).
    expect(screen.queryByRole('status')).toBeNull();
    const trigger = openAgents();
    const agent = screen.getByRole('button', { name: /^Researcher/ });
    agent.focus();
    fireEvent.click(agent);
    await expectClosed(trigger);
    setCatalogs({
      'in-memory': {
        status: 'success',
        models: [{ id: 'later-model', name: 'Later model' }],
      },
    });
    expect(selection()).toEqual({ kind: 'agent', agentId: managedId });
    expect(onChange).toHaveBeenCalledOnce();
    expect(screen.getByRole('textbox', { name: 'Routine prompt' })).toBe(
      prompt
    );
    expect((prompt as HTMLTextAreaElement).value).toBe('Keep writing');
  });

  it('shows a retired Macro model as its replacement without changing the draft', () => {
    setCatalogs({
      'in-memory': {
        status: 'success',
        models: [{ id: Model.gpt62Sol, name: 'GPT-6.2 Sol' }],
      },
    });
    const { onChange } = mount({ kind: 'model', model: 'openai/gpt-5.6' });
    expect(
      screen.getByRole('button', { name: 'Choose an agent or model' })
        .textContent
    ).toContain('GPT-6.2 Sol');
    expect(screen.queryByRole('status')).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });

  it('keeps a model id another runtime saved, even one Macro retired', () => {
    mount({
      kind: 'agent',
      agentId: externalId,
      modelOverride: 'openai/gpt-5.6',
    });
    expect(screen.getByRole('status').textContent).toContain(
      'model "openai/gpt-5.6" is not available'
    );
  });

  it('retains a saved model when discovery fails or returns an empty catalog', () => {
    setCatalogs({ 'in-memory': { status: 'error', models: [] } });
    const { onChange } = mount({ kind: 'model', model: 'saved-model' });
    expect(screen.getByRole('status').textContent).toContain(
      'Could not load models'
    );
    setCatalogs({ 'in-memory': { status: 'success', models: [] } });
    expect(screen.getByRole('status').textContent).toContain(
      'returned no models'
    );
    expect(onChange).not.toHaveBeenCalled();
  });

  it('bounds unexpected discovery errors locally and offers retry without touching the prompt', () => {
    let failed = true;
    const { onChange } = mount(
      { kind: 'model', model: 'saved-model' },
      {
        createModels(agent) {
          if (failed) throw new Error('Discovery failed');
          return createComposerModels(agent);
        },
      }
    );
    const prompt = screen.getByRole('textbox', { name: 'Routine prompt' });
    fireEvent.input(prompt, { target: { value: 'Preserved prompt' } });
    expect(screen.getByRole('status').textContent).toContain(
      'Model: saved-model'
    );
    failed = false;
    fireEvent.click(screen.getByRole('button', { name: 'Retry choices' }));
    expect(
      screen.getByRole('button', { name: 'Choose an agent or model' })
    ).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Routine prompt' })).toBe(
      prompt
    );
    expect((prompt as HTMLTextAreaElement).value).toBe('Preserved prompt');
    expect(onChange).not.toHaveBeenCalled();
  });

  it('bounds suspension locally so a pending discovery cannot detach the prompt', async () => {
    let resolve!: (models: { id: string }[]) => void;
    const { onChange } = mount(
      { kind: 'model', model: 'saved-model' },
      {
        createModels() {
          const [models] = createResource(
            () =>
              new Promise<{ id: string }[]>((done) => {
                resolve = done;
              })
          );
          return {
            models: () => models() ?? [],
            message: () => 'Loading models',
          };
        },
      }
    );
    const prompt = screen.getByRole('textbox', { name: 'Routine prompt' });
    fireEvent.input(prompt, { target: { value: 'Still here' } });
    expect(screen.getByRole('status').textContent).toContain(
      'Loading model and agent choices'
    );
    resolve([{ id: 'saved-model' }]);
    await screen.findByRole('button', { name: 'Choose an agent or model' });
    expect(screen.getByRole('textbox', { name: 'Routine prompt' })).toBe(
      prompt
    );
    expect((prompt as HTMLTextAreaElement).value).toBe('Still here');
    expect(onChange).not.toHaveBeenCalled();
  });
});
