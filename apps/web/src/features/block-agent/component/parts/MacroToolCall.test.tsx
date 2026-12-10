/**
 * @vitest-environment jsdom
 */

import { cleanup, render } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { MacroToolCall } from './MacroToolCall';
import type { ToolCallCommon, ToolCallContext } from './shared';

afterEach(cleanup);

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

describe('MacroToolCall Delegate rendering with harness-injected acting_as', () => {
  it('renders the real Delegate active card instead of staying stuck on delegate-preparing-row', () => {
    const view = render(() => (
      <MacroToolCall
        detail={{
          kind: 'macro',
          input: {
            acting_as: 'owner',
            title: 'Scan inbox and channels',
            task: 'Review unread inbox threads and channel updates.',
            mode: 'active',
            tier: 'hydrogen',
          },
          output: {
            runId: RUN_ID,
            title: 'Scan inbox and channels',
            mode: 'active',
            status: 'running',
            model: 'google/gemini-4-hydrogen',
            tier: 'hydrogen',
            reasoningEffort: 'low',
            result: '',
          },
          error: null,
        }}
        common={delegateCommon({ status: 'completed' })}
        context={baseContext}
      />
    ));

    expect(view.queryByTestId('delegate-preparing-row')).toBeNull();
    const card = view.getByTestId('delegate-active-card');
    expect(card.dataset.runId).toBe(RUN_ID);
    expect(card.dataset.status).toBe('running');
    expect(card.textContent).toContain('Scan inbox and channels');
    expect(card.textContent).toContain('Hydrogen Low');
    expect(
      view.getByRole('button', { name: 'Open Scan inbox and channels' })
    ).toBeTruthy();
    expect(
      view.getByRole('button', { name: 'Stop Scan inbox and channels' })
    ).toBeTruthy();
  });

  it('renders the settled Delegate card with Done and Open when completed with acting_as', () => {
    const view = render(() => (
      <MacroToolCall
        detail={{
          kind: 'macro',
          input: {
            acting_as: 'requester',
            title: 'Scan inbox and channels',
            task: 'Review unread inbox threads and channel updates.',
            mode: 'active',
            tier: 'hydrogen',
          },
          output: {
            runId: RUN_ID,
            title: 'Scan inbox and channels',
            mode: 'active',
            status: 'completed',
            model: 'google/gemini-4-hydrogen',
            tier: 'hydrogen',
            reasoningEffort: 'low',
            result: 'Summarized 3 active threads.',
          },
          error: null,
        }}
        common={delegateCommon({ status: 'completed' })}
        context={{ ...baseContext, inFlight: false }}
      />
    ));

    expect(view.queryByTestId('delegate-preparing-row')).toBeNull();
    const card = view.getByTestId('delegate-active-card');
    expect(card.dataset.status).toBe('completed');
    expect(card.textContent).toContain('Done');
    expect(card.textContent).toContain('Hydrogen Low');
    expect(card.textContent).toContain('Summarized 3 active threads.');
    expect(
      view.getByRole('button', { name: 'Open Scan inbox and channels' })
    ).toBeTruthy();
    expect(
      view.queryByRole('button', { name: 'Stop Scan inbox and channels' })
    ).toBeNull();
  });

  it('shows delegate-preparing-row with the extracted partial title while active args stream', () => {
    const view = render(() => (
      <MacroToolCall
        detail={{
          kind: 'macro',
          input: {
            acting_as: 'owner',
            title: 'Scan inbox and channels',
          },
          output: null,
          error: null,
        }}
        common={delegateCommon({ status: 'running' })}
        context={baseContext}
      />
    ));

    expect(view.queryByTestId('delegate-active-card')).toBeNull();
    const preparing = view.getByTestId('delegate-preparing-row');
    expect(preparing.textContent).toContain('Scan inbox and channels');
  });

  it('does not leave a settled unparseable Delegate call stuck on delegate-preparing-row', () => {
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

    expect(view.queryByTestId('delegate-preparing-row')).toBeNull();
    expect(view.queryByTestId('delegate-active-card')).toBeNull();
  });
});
