/**
 * @vitest-environment jsdom
 */

import {
  publishSessionTurn,
  resetSessionTurns,
} from '@core/agent-session/session-turn';
import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { MacroToolCall } from './MacroToolCall';
import type { ToolCallCommon, ToolCallContext } from './shared';

afterEach(() => {
  cleanup();
  resetSessionTurns();
});

const RUN_ID = '0195d721-1730-7cda-a72e-855bec53411e';

const baseContext: ToolCallContext = {
  sessionId: '0195d721-1730-7cda-a72e-855bec534110',
  messageId: '0195d721-1730-7cda-a72e-855bec534110:0:agent',
  partIndex: 0,
  inFlight: true,
  followedBy: () => false,
};

function delegateCommon(overrides?: Partial<ToolCallCommon>): ToolCallCommon {
  return {
    id: 'call-delegate-1',
    label: 'Delegate',
    status: 'running',
    unsuccessful: false,
    stopped: false,
    trailing: undefined,
    ...overrides,
  };
}

const DELEGATE_INPUT = {
  acting_as: 'owner',
  title: 'Scan inbox and channels',
  task: 'Review unread inbox threads and channel updates.',
  mode: 'active',
  tier: 'hydrogen',
};

function delegateOutput(status: 'running' | 'completed', result = '') {
  return {
    runId: RUN_ID,
    title: 'Scan inbox and channels',
    mode: 'active',
    status,
    model: 'google/gemini-4-hydrogen',
    tier: 'hydrogen',
    reasoningEffort: 'low',
    result,
  };
}

function renderDelegate(
  status: 'running' | 'completed',
  result?: string,
  context: ToolCallContext = baseContext
) {
  return render(() => (
    <MacroToolCall
      detail={{
        kind: 'macro',
        input: DELEGATE_INPUT,
        output: delegateOutput(status, result),
        error: null,
      }}
      common={delegateCommon({ status: 'completed' })}
      context={context}
    />
  ));
}

function expand(view: ReturnType<typeof render>) {
  const row = view.getByTestId('delegate-row');
  const toggle = row.querySelector('[aria-expanded]');
  if (!(toggle instanceof HTMLElement)) throw new Error('no toggle');
  fireEvent.click(toggle);
}

describe('MacroToolCall Delegate rendering', () => {
  it('renders a running delegation as a plain tool row, without a model badge', () => {
    const view = renderDelegate('running');

    const row = view.getByTestId('delegate-row');
    expect(row.dataset.runId).toBe(RUN_ID);
    expect(row.dataset.status).toBe('running');
    expect(row.textContent).toContain('Scan inbox and channels');
    expect(row.textContent).toContain('Running');
    expect(view.container.textContent).not.toContain('Hydrogen');
    expect(view.queryByTestId('delegate-details')).toBeNull();
  });

  it('opens the subagent session and stop from the expanded row while running', () => {
    const view = renderDelegate('running');
    expand(view);

    expect(view.getByTestId('delegate-details')).toBeTruthy();
    expect(view.getByRole('button', { name: /Open session/ })).toBeTruthy();
    expect(view.getByRole('button', { name: 'Stop' })).toBeTruthy();
  });

  it('says Done with the result and no Stop once the run completed', () => {
    const view = renderDelegate('completed', 'Summarized 3 active threads.', {
      ...baseContext,
      inFlight: false,
    });

    const row = view.getByTestId('delegate-row');
    expect(row.dataset.status).toBe('completed');
    expect(row.textContent).toContain('Done');
    expand(view);
    expect(view.getByTestId('delegate-details').textContent).toContain(
      'Summarized 3 active threads.'
    );
    expect(view.getByRole('button', { name: /Open session/ })).toBeTruthy();
    expect(view.queryByRole('button', { name: 'Stop' })).toBeNull();
  });

  it('stays running while the subagent session still works after the run reported done', () => {
    publishSessionTurn(RUN_ID, 'running');
    const view = renderDelegate('completed', 'Partial answer.', {
      ...baseContext,
      inFlight: false,
    });

    const row = view.getByTestId('delegate-row');
    expect(row.dataset.status).toBe('running');
    expect(row.textContent).not.toContain('Done');

    publishSessionTurn(RUN_ID, 'idle');
    expect(row.dataset.status).toBe('completed');
    expect(row.textContent).toContain('Done');
  });

  it('shows the partial title on a plain tool row while arguments stream', () => {
    const view = render(() => (
      <MacroToolCall
        detail={{
          kind: 'macro',
          input: { acting_as: 'owner', title: 'Scan inbox and channels' },
          output: null,
          error: null,
        }}
        common={delegateCommon({ status: 'running' })}
        context={baseContext}
      />
    ));

    expect(view.queryByTestId('delegate-row')).toBeNull();
    expect(view.container.textContent).toContain('Scan inbox and channels');
  });

  it('settles an unparseable failed Delegate call as an ordinary row', () => {
    const view = render(() => (
      <MacroToolCall
        detail={{
          kind: 'macro',
          input: { title: 'Scan inbox and channels' },
          output: null,
          error: 'tool failed',
        }}
        common={delegateCommon({ status: 'failed' })}
        context={{ ...baseContext, inFlight: false }}
      />
    ));

    expect(view.queryByTestId('delegate-row')).toBeNull();
    expect(view.container.textContent).toContain('Delegate');
  });
});
