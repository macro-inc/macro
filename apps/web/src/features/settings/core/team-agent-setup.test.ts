import type { ComputerStatus } from '@service-auth/computers';
import { afterEach, describe, expect, it } from 'vitest';
import { forgetSetupTiming } from '../computers/core/setup-progress';
import {
  agentSetupStages,
  teamAgentComputer,
  teamAgentRunState,
  teamAgentSetupStep,
} from './team-agent-setup';

const computer: ComputerStatus = {
  id: 'computer-ada',
  name: 'Ada',
  vcpus: 4,
  memoryGib: 8,
  diskGib: 100,
  catalogEntry: 'standard@2026-11',
  status: 'setting_up',
  setup: { step: 'booting', position: 2, total: 4 },
  poweredOn: false,
  agentCount: 0,
  purchasedBy: 'macro|maya@example.com',
  createdAt: '2026-11-13T09:00:00Z',
};

afterEach(() => forgetSetupTiming(computer.id));

describe('teamAgentRunState', () => {
  it('reads a status this build does not know as not running', () => {
    const unknown = JSON.parse('{"status":"hibernating"}');
    expect(teamAgentRunState(unknown)).toBe('not_running');
  });

  it('follows the computer while it is being set up, failed, off, or gone', () => {
    expect(teamAgentRunState({ status: 'provisioning' })).toBe('setting_up');
    // The computer is up but the agent hasn't come online yet.
    expect(teamAgentRunState({ status: 'starting' })).toBe('setting_up');
    expect(teamAgentRunState({ status: 'failed' })).toBe('setup_failed');
    expect(teamAgentRunState({ status: 'paused' })).toBe('offline');
    expect(teamAgentRunState({ status: 'released' })).toBe('not_running');
    expect(teamAgentRunState({ status: 'running' })).toBe('running');
  });

  // `unhealthy` is the server's word for a computer past setup that a fleet
  // check found unreachable, or that crashed and is restarting.
  it('reads an unhealthy agent as offline for every member', () => {
    expect(teamAgentRunState({ status: 'unhealthy' })).toBe('offline');
  });
});

describe('teamAgentSetupStep', () => {
  it('names the step the computer is on', () => {
    expect(teamAgentSetupStep(computer)).toBe('Starting up');
    expect(
      teamAgentSetupStep({
        ...computer,
        status: 'purchasing',
        setup: { step: 'creating', position: 1, total: 4 },
      })
    ).toBe('Creating the computer');
  });

  it('has no step once the computer is up or setup has failed', () => {
    expect(
      teamAgentSetupStep({ ...computer, status: 'ready', setup: undefined })
    ).toBeUndefined();
    expect(
      teamAgentSetupStep({ ...computer, status: 'failed' })
    ).toBeUndefined();
    expect(teamAgentSetupStep(undefined)).toBeUndefined();
  });
});

describe('teamAgentComputer', () => {
  it("finds the agent's computer, and none before it is bought", () => {
    expect(teamAgentComputer({ computerId: 'computer-ada' }, [computer])).toBe(
      computer
    );
    expect(teamAgentComputer({ computerId: null }, [computer])).toBeUndefined();
  });
});

describe('agentSetupStages', () => {
  const hello = (stages: ReturnType<typeof agentSetupStages>) =>
    stages.find((stage) => stage.id === 'brain')?.state;

  it("lists the computer's stages, without a Claude sign-in, then the hello", () => {
    const stages = agentSetupStages({ status: 'provisioning' }, computer);
    expect(stages.map((stage) => stage.id)).toEqual([
      'creating',
      'booting',
      'connecting',
      'brain',
    ]);
    expect(hello(stages)).toBe('upcoming');
  });

  it('is on the hello once the computer is up, and done when the agent runs', () => {
    const up = { ...computer, status: 'ready' as const, setup: undefined };
    expect(hello(agentSetupStages({ status: 'starting' }, up))).toBe('current');
    expect(hello(agentSetupStages({ status: 'running' }, up))).toBe('done');
    expect(hello(agentSetupStages({ status: 'failed' }, up))).toBe('failed');
  });

  it("marks the hello failed, not the computer, when the agent didn't start on a connected computer", () => {
    const failed: ComputerStatus = {
      ...computer,
      status: 'failed',
      setup: undefined,
      harnessId: 'harness-ada',
      failure: 'agent_not_started',
      failureReason: "The agent teammate didn't start on its computer.",
    };
    expect(
      agentSetupStages({ status: 'failed' }, failed).map(
        ({ id, state, detail }) => ({ id, state, detail })
      )
    ).toEqual([
      { id: 'creating', state: 'done', detail: undefined },
      { id: 'booting', state: 'done', detail: undefined },
      { id: 'connecting', state: 'done', detail: undefined },
      {
        id: 'brain',
        state: 'failed',
        detail:
          "The agent teammate didn't start on its computer. Its computer is set up and connected. Retry starts the agent again on it; contact support if it fails again.",
      },
    ]);
  });

  it('starts at creating the computer before the computer is known', () => {
    expect(agentSetupStages({ status: 'provisioning' }, undefined)).toEqual([
      { id: 'creating', label: 'Creating the computer', state: 'current' },
      { id: 'brain', label: 'Load agent brain', state: 'upcoming' },
    ]);
  });
});
