import type {
  RoutineTemplate,
  ScheduledAction,
} from '@service-scheduled-action/generated/schemas';
import { describe, expect, it, vi } from 'vitest';
import type { ScheduleDraft } from '../core/draft';
import { type KnobEntity, withKnobValue } from '../core/knobs';
import {
  clampDescription,
  createEmptyDraft,
  draftSteps,
  validateRoutineDraft,
  withDraftSteps,
  withNewDraftSteps,
} from '../core/routine-draft';
import { codeSteps } from '../core/routine-steps';
import {
  type TemplateDraft,
  templateDraftFor,
  templateReview,
  withPickedItemsShared,
} from '../core/template-draft';
import {
  draftFromSchedule,
  draftFromTemplateDraft,
  draftFromTemplateUpdate,
  draftToActivation,
  draftToCreateBody,
  draftToTemplateUpdateBody,
  draftToUpdateBody,
  isUnchangedUpdate,
  MissingMentionError,
  onceFromCron,
  routineTargetKind,
  scheduleToDuplicateBody,
} from './routine-draft';
import { templateItems } from './templates';

vi.mock('@core/component/AI/constant', () => ({
  DEFAULT_MODEL: 'claude-sonnet-4-6',
}));
vi.mock('@core/constant/allBlocks', () => ({
  blockNameToDefaultFile: () => 'New routine',
}));

const cron: ScheduledAction = {
  id: 'cron-id',
  owner: 'macro|owner@example.com',
  name: 'Weekly summary',
  kind: 'Agent',
  trigger: {
    type: 'cron',
    schedule: '0 30 10 * * 2,4',
    timezone: 'America/New_York',
  },
  task: {
    model: 'claude-sonnet-4-6',
    user_prompt: 'Summarize updates',
    prompt: '',
  },
  enabled: true,
  run_visibility: 'unlisted',
  created_at: '2026-09-22T12:00:00Z',
  updated_at: '2026-09-22T12:00:00Z',
  configuration_revision: 1,
};
const events: ScheduledAction = {
  ...cron,
  trigger: { type: 'events', filters: [{ events: ['document.updated'] }] },
};

// Cached responses from before tagged triggers were introduced.
const { trigger: _trigger, ...common } = cron;
const legacy = {
  ...common,
  schedule: '0 30 10 * * 2,4',
  timezone: 'America/New_York',
} as unknown as ScheduledAction;

function draft(): ScheduleDraft {
  return {
    ...createEmptyDraft('anthropic/claude-sonnet-4-5'),
    name: ' Summary ',
    prompt: ' Summarize updates ',
  };
}

const agentId = '0195a096-3d24-7000-8000-000000000001';

function loadedDraft(action: ScheduledAction): ScheduleDraft {
  const result = draftFromSchedule(action);
  if (!result) throw new Error('Expected an editable draft');
  return result;
}

describe('routine execution payloads', () => {
  it.each([
    {
      model: 'retired-model',
      target: { kind: 'model', model: 'retired-model' },
    },
    { agent: { bot_id: agentId }, target: { kind: 'agent', agentId } },
    {
      agent: { bot_id: agentId },
      model: null,
      target: { kind: 'agent', agentId },
    },
    {
      agent: { bot_id: agentId },
      model: 'runtime/custom',
      target: { kind: 'agent', agentId, modelOverride: 'runtime/custom' },
    },
  ])(
    'decodes and creates model and agent targets: %j',
    ({ target, ...selection }) => {
      const action = {
        ...cron,
        task: {
          prompt: 'System instructions',
          user_prompt: 'User instructions',
          ...selection,
        },
      };
      const restored = loadedDraft(action);
      expect(restored.target).toEqual(target);
      expect(restored.prompt).toBe('User instructions');
      const created = draftToCreateBody(restored);
      expect(created.task).toMatchObject({ user_prompt: 'User instructions' });
      expect(
        draftFromSchedule({ ...action, task: created.task })?.target
      ).toEqual(target);
    }
  );

  it('refuses a task with neither a model nor an agent rather than falling back', () => {
    const action = { ...cron, task: { prompt: '', user_prompt: '' } };
    expect(draftFromSchedule(action)).toBeUndefined();
    expect(draftToUpdateBody(draft(), action)).toBeUndefined();
  });

  it.each([
    { model: 'retired-model' },
    { agent: { bot_id: agentId, future_setting: true } },
    { agent: { bot_id: agentId }, model: null },
    { agent: { bot_id: agentId }, model: 'runtime/custom' },
  ])(
    'preserves exact task and configuration for unedited drafts: %j',
    (selection) => {
      const action = {
        ...cron,
        name: ' Untrimmed name ',
        trigger: {
          type: 'cron' as const,
          schedule: '0 */15 * * * * 2027',
          timezone: 'UTC',
        },
        task: {
          future: { nested: [1, null, 'value'] },
          prompt: ' System instructions\n',
          user_prompt: ' User instructions\n',
          ...selection,
        },
      };
      const before = JSON.stringify(action.task);
      const body = draftToUpdateBody(loadedDraft(action), action);
      expect(body).toEqual({
        name: action.name,
        trigger: action.trigger,
        kind: action.kind,
        task: action.task,
        run_visibility: action.run_visibility,
      });
      expect(JSON.stringify(body?.task)).toBe(before);
      expect(body?.task).toBe(action.task);
      expect(scheduleToDuplicateBody(action)?.task).toBe(action.task);
    }
  );

  it('edits only the user prompt and keeps system instructions and extension fields', () => {
    const action = {
      ...cron,
      task: {
        ...cron.task,
        agent: { bot_id: agentId },
        prompt: 'System instructions',
        extra: { tools: ['search'] },
      },
    };
    const body = draftToUpdateBody(
      { ...loadedDraft(action), prompt: ' New prompt ' },
      action
    );
    expect(body?.task).toEqual({ ...action.task, user_prompt: 'New prompt' });
    expect(action.task).toHaveProperty('user_prompt', 'Summarize updates');
  });

  it('switches model to agent, clears overrides, changes agents, and explicitly switches back', () => {
    const action = {
      ...cron,
      task: { ...cron.task, prompt: 'System instructions', extra: true },
    };
    const initial = loadedDraft(action);
    const agentBody = draftToUpdateBody(
      { ...initial, target: { kind: 'agent', agentId } },
      action
    );
    expect(agentBody?.task).toEqual({
      prompt: 'System instructions',
      user_prompt: 'Summarize updates',
      extra: true,
      agent: { bot_id: agentId },
    });
    if (!agentBody) throw new Error('Expected an update');
    const agentAction = {
      ...action,
      task: { ...agentBody.task, agent: { bot_id: agentId, extra: true } },
    };
    const overrideBody = draftToUpdateBody(
      {
        ...loadedDraft(agentAction),
        target: { kind: 'agent', agentId, modelOverride: 'runtime/custom' },
      },
      agentAction
    );
    expect(overrideBody?.task).toEqual({
      ...agentAction.task,
      model: 'runtime/custom',
    });
    if (!overrideBody) throw new Error('Expected an update');
    const overrideAction = { ...agentAction, task: overrideBody.task };
    const defaultBody = draftToUpdateBody(
      { ...loadedDraft(overrideAction), target: { kind: 'agent', agentId } },
      overrideAction
    );
    expect(defaultBody?.task).not.toHaveProperty('model');
    expect(defaultBody?.task).toHaveProperty('agent', {
      bot_id: agentId,
      extra: true,
    });
    const differentAgentId = '0195a096-3d24-7000-8000-000000000002';
    const changedAgent = draftToUpdateBody(
      {
        ...loadedDraft(overrideAction),
        target: { kind: 'agent', agentId: differentAgentId },
      },
      overrideAction
    );
    expect(changedAgent?.task).toMatchObject({
      agent: { bot_id: differentAgentId },
    });
    expect(changedAgent?.task).not.toHaveProperty('model');
    const modelBody = draftToUpdateBody(
      {
        ...loadedDraft(overrideAction),
        target: { kind: 'model', model: 'new-model' },
      },
      overrideAction
    );
    expect(modelBody?.task).toEqual({
      ...overrideAction.task,
      agent: null,
      model: 'new-model',
    });
  });

  it('rejects invalid targets on creation', () => {
    expect(() =>
      draftToCreateBody({ ...draft(), target: { kind: 'model', model: ' ' } })
    ).toThrow();
  });
});

describe('cron routine payloads', () => {
  it('creates a canonical trigger without legacy fields', () => {
    const body = draftToCreateBody(draft());
    expect(body).toMatchObject({
      name: 'Summary',
      enabled: true,
      trigger: { type: 'cron', schedule: '0 0 9 * * 2,3,4,5,6' },
      task: { user_prompt: 'Summarize updates' },
    });
    expect(body).not.toHaveProperty('schedule');
    expect(body).not.toHaveProperty('timezone');
  });

  it.each([cron, legacy])(
    'loads and updates cron while preserving its timezone',
    (action) => {
      expect(draftFromSchedule(action)).toMatchObject({
        time: '10:30',
        daysOfWeek: ['2', '4'],
        prompt: 'Summarize updates',
      });
      const body = draftToUpdateBody(draft(), action);
      expect(body).toMatchObject({
        trigger: { type: 'cron', timezone: 'America/New_York' },
      });
      expect(body).not.toHaveProperty('schedule');
      expect(body).not.toHaveProperty('timezone');
    }
  );

  it('retains a legacy cached schedule when adding a channel event', () => {
    const loaded = draftFromSchedule(legacy)!;
    expect(loaded.triggers).toHaveLength(1);
    const body = draftToUpdateBody(
      {
        ...loaded,
        triggers: [
          ...loaded.triggers!,
          { kind: 'event', id: 'new', events: ['channel.message_posted'] },
        ],
      },
      legacy
    );
    expect(body).toMatchObject({
      trigger: {
        type: 'multiple',
        triggers: [
          {
            type: 'cron',
            schedule: '0 30 10 * * 2,4',
            timezone: 'America/New_York',
          },
          { type: 'events', filters: [{ events: ['channel.message_posted'] }] },
        ],
      },
    });
  });

  it.each([cron, legacy])(
    'duplicates cron without changing its expression or task',
    (action) => {
      expect(scheduleToDuplicateBody(action)).toEqual({
        name: 'Weekly summary copy',
        enabled: true,
        kind: 'Agent',
        task: cron.task,
        trigger: cron.trigger,
        run_visibility: 'unlisted',
      });
    }
  );

  it('keeps a paused routine paused when duplicating it', () => {
    expect(scheduleToDuplicateBody({ ...cron, enabled: false })).toEqual({
      name: 'Weekly summary copy',
      enabled: false,
      kind: 'Agent',
      task: cron.task,
      trigger: cron.trigger,
      run_visibility: 'unlisted',
    });
  });

  it('duplicates API-written cron expressions losslessly', () => {
    const trigger = {
      type: 'cron' as const,
      schedule: '0 */15 * * * * 2027',
      timezone: 'UTC',
    };
    expect(scheduleToDuplicateBody({ ...cron, trigger })).toMatchObject({
      trigger,
    });
  });

  it.each([events, { ...events, schedule: '0 0 9 * * 2', timezone: 'UTC' }])(
    'edits and duplicates canonical event triggers without using stale legacy cron fields',
    (action) => {
      const loaded = draftFromSchedule(action)!;
      expect(loaded.triggers).toMatchObject([
        { kind: 'event', events: ['document.updated'] },
      ]);
      expect(draftToUpdateBody(loaded, action)).toMatchObject({
        trigger: action.trigger,
      });
      expect(scheduleToDuplicateBody(action)).toMatchObject({
        trigger: action.trigger,
      });
    }
  );

  it('prefers canonical cron fields over deprecated aliases', () => {
    const action = { ...cron, schedule: '0 0 1 * * 1', timezone: 'UTC' };
    expect(draftFromSchedule(action)?.time).toBe('10:30');
    expect(scheduleToDuplicateBody(action)).toMatchObject({
      trigger: cron.trigger,
    });
  });
});

describe('one-off routines', () => {
  it('preserves the instant of a year-bounded cron in another timezone', () => {
    const once = onceFromCron('0 0 9 3 10 * 2030', 'America/New_York');
    expect(new Date(once!.onceAt).toISOString()).toBe(
      '2030-10-03T13:00:00.000Z'
    );
  });
  it('keeps an unchanged one-off trigger and its timezone when editing instructions', () => {
    const routine = {
      ...cron,
      trigger: {
        type: 'cron' as const,
        schedule: '12 0 9 3 10 * 2030',
        timezone: 'America/New_York',
      },
    };
    const draft = loadedDraft(routine);
    expect(draft.frequency).toBe('once');
    expect(
      draftToUpdateBody({ ...draft, prompt: 'New instructions' }, routine)
    ).toEqual(expect.objectContaining({ trigger: routine.trigger }));
    const created = draftToCreateBody(draft);
    expect(
      created && 'trigger' in created ? created.trigger : undefined
    ).toEqual({ type: 'once', at: '2030-10-03T13:00:12.000Z' });
  });
  it('rejects past one-off creation but permits editing a completed routine', () => {
    const once = {
      ...draft(),
      frequency: 'once' as const,
      onceAt: '2000-01-01T09:00',
    };
    expect(validateRoutineDraft(once, true)).toBe(
      'Choose a time in the future.'
    );
    expect(validateRoutineDraft(once)).toBeNull();
  });
  it('rejects empty weekdays and invalid timezones', () => {
    expect(
      validateRoutineDraft({ ...draft(), frequency: 'week', daysOfWeek: [] })
    ).toBe('Select at least one day.');
    expect(
      validateRoutineDraft({ ...draft(), timezone: 'Mars/Olympus' })
    ).toContain('valid time zone');
  });
});

describe('run visibility', () => {
  it('creates routines whose runs are hidden unless shown', () => {
    expect(draftToCreateBody(draft())).toMatchObject({
      run_visibility: 'unlisted',
    });
    expect(
      draftToCreateBody({ ...draft(), runVisibility: 'listed' })
    ).toMatchObject({ run_visibility: 'listed' });
  });

  it('loads, changes, and duplicates the setting', () => {
    const shown: ScheduledAction = { ...cron, run_visibility: 'listed' };
    const loaded = loadedDraft(shown);
    expect(loaded.runVisibility).toBe('listed');
    expect(draftToUpdateBody(loaded, shown)).toMatchObject({
      run_visibility: 'listed',
    });
    expect(
      draftToUpdateBody({ ...loaded, runVisibility: 'unlisted' }, shown)
    ).toMatchObject({ run_visibility: 'unlisted' });
    expect(scheduleToDuplicateBody(shown)).toMatchObject({
      run_visibility: 'listed',
    });
  });

  it('keeps the stored setting for a draft saved before it existed', () => {
    const shown: ScheduledAction = { ...cron, run_visibility: 'listed' };
    const { runVisibility: _, ...older } = loadedDraft(shown);
    expect(draftToUpdateBody(older, shown)).toMatchObject({
      run_visibility: 'listed',
    });
  });
});

describe('routine required apps', () => {
  it('reads, creates, and updates the apps a routine requires', () => {
    const withApps: ScheduledAction = {
      ...cron,
      task: {
        model: 'claude-sonnet-4-6',
        user_prompt: 'Summarize updates',
        prompt: '',
        mcp_servers: [{ app_slug: 'linear', server_name: 'Linear' }],
      },
    };
    const restored = loadedDraft(withApps);
    expect(restored.apps).toEqual([
      { app_slug: 'linear', server_name: 'Linear' },
    ]);
    expect(draftToCreateBody(restored).task.mcp_servers).toEqual([
      { app_slug: 'linear', server_name: 'Linear' },
    ]);
    expect(draftToCreateBody(loadedDraft(cron)).task.mcp_servers).toEqual([]);

    // Untouched apps keep the stored task as it was.
    expect(draftToUpdateBody(restored, withApps)?.task).toBe(withApps.task);

    // Removing every app sends an explicit empty list.
    expect(
      draftToUpdateBody({ ...restored, apps: [] }, withApps)?.task
    ).toEqual({
      model: 'claude-sonnet-4-6',
      user_prompt: 'Summarize updates',
      prompt: '',
      mcp_servers: [],
    });

    expect(
      draftToUpdateBody(
        {
          ...loadedDraft(cron),
          apps: [{ app_slug: 'slack', server_name: 'Slack' }],
        },
        cron
      )?.task
    ).toEqual({
      model: 'claude-sonnet-4-6',
      user_prompt: 'Summarize updates',
      prompt: '',
      mcp_servers: [{ app_slug: 'slack', server_name: 'Slack' }],
    });
  });
});

describe('routines with steps', () => {
  const program: ScheduledAction = {
    ...events,
    trigger: {
      type: 'events',
      filters: [{ events: ['email.message_received'] }],
    },
    task: {
      steps: [
        {
          type: 'code',
          id: 'archive_it',
          title: 'Archive it',
          source: 'export async function main() {}',
        },
        { type: 'agent', model: 'claude', instructions: 'Draft a reply' },
      ],
    },
  };

  it('edits a stored program and keeps its untouched task', () => {
    const parsed = draftFromSchedule(program);
    expect(parsed?.steps?.map((step) => step.kind)).toEqual(['code', 'agent']);
    expect(parsed?.prompt).toBe('Draft a reply');
    expect(validateRoutineDraft(parsed!)).toBeNull();
    // Unchanged steps write back the exact stored task.
    expect(draftToUpdateBody(parsed!, program)?.task).toBe(program.task);
    // Analytics count a routine with steps as one.
    expect(routineTargetKind(program)).toBe('steps');
    expect(routineTargetKind(cron)).toBe('model');
    const edited = {
      ...parsed!,
      steps: parsed!.steps!.slice(0, 1),
    };
    expect(draftToUpdateBody(edited, program)?.task).toEqual({
      steps: [
        {
          type: 'code',
          id: 'archive_it',
          title: 'Archive it',
          source: 'export async function main() {}',
        },
      ],
    });
  });

  it('recognizes a save that writes back what is stored, so it is skipped', () => {
    const parsed = draftFromSchedule(program)!;
    // Blurring a field without changing it, or picking the same value again,
    // makes a new draft with the same content.
    const repicked = {
      ...parsed,
      steps: parsed.steps!.map((step) =>
        step.kind === 'code' ? { ...step, knobs: [...step.knobs] } : { ...step }
      ),
    };
    for (const draft of [parsed, repicked]) {
      const body = draftToUpdateBody(draft, program)!;
      expect(isUnchangedUpdate(body, program)).toBe(true);
    }
    const unchangedCron = draftToUpdateBody(draftFromSchedule(cron)!, cron)!;
    expect(isUnchangedUpdate(unchangedCron, cron)).toBe(true);

    const renamed = draftToUpdateBody({ ...parsed, name: 'Renamed' }, program)!;
    expect(isUnchangedUpdate(renamed, program)).toBe(false);
    const described = draftToUpdateBody(
      { ...parsed, description: 'Triage mail' },
      program
    )!;
    expect(isUnchangedUpdate(described, program)).toBe(false);
    const archivedOnly = draftToUpdateBody(
      { ...parsed, steps: parsed.steps!.slice(0, 1) },
      program
    )!;
    expect(isUnchangedUpdate(archivedOnly, program)).toBe(false);
  });

  it('keeps the sub-routines its program defines across edits and copies', () => {
    const checkReplies = {
      id: 'check_replies',
      name: 'Check for replies',
      trigger: { type: 'once' as const, after_minutes: 60 },
      inputs: [{ name: 'threadId', type: 'text' as const }],
      steps: [
        {
          type: 'code' as const,
          id: 'look',
          title: 'Look for replies',
          source: 'export async function main() {}',
        },
      ],
    };
    const parent: ScheduledAction = {
      ...program,
      task: { ...program.task, sub_routines: [checkReplies] },
    };
    const parsed = draftFromSchedule(parent)!;
    expect(parsed.subRoutines).toEqual([checkReplies]);
    // Unchanged, it writes back what is stored.
    expect(isUnchangedUpdate(draftToUpdateBody(parsed, parent)!, parent)).toBe(
      true
    );
    // An edit to the routine's steps sends its definitions with them: an
    // update without them would delete them.
    const edited = draftToUpdateBody(
      { ...parsed, steps: parsed.steps!.slice(0, 1) },
      parent
    )!;
    expect(edited.task).toMatchObject({ sub_routines: [checkReplies] });
    // An edit to a definition alone is a change.
    const renamed = {
      ...parsed,
      subRoutines: [{ ...checkReplies, name: 'Look again' }],
    };
    const body = draftToUpdateBody(renamed, parent)!;
    expect(isUnchangedUpdate(body, parent)).toBe(false);
    expect(body.task).toMatchObject({
      sub_routines: [{ id: 'check_replies', name: 'Look again' }],
    });
    expect(draftToCreateBody(parsed).task).toMatchObject({
      sub_routines: [checkReplies],
    });
    // Removing the last one says so, or the scheduler refuses the update.
    expect(
      draftToUpdateBody({ ...parsed, subRoutines: [] }, parent)!.task
    ).toMatchObject({ sub_routines: [] });
    // A lone Ask AI step with definitions stays a program.
    const agentOnly = parsed.steps!.filter((step) => step.kind === 'agent');
    expect(
      draftToCreateBody({ ...parsed, steps: agentOnly.slice(0, 1) }).task
    ).toMatchObject({ sub_routines: [checkReplies] });
  });

  it('sends back the inputs a spawned routine was started with', () => {
    const inputs = [
      { name: 'threadId', type: 'text' as const, value: 'thread-1' },
    ];
    const spawned: ScheduledAction = {
      ...program,
      task: { ...program.task, inputs },
    };
    const parsed = draftFromSchedule(spawned)!;
    expect(
      isUnchangedUpdate(draftToUpdateBody(parsed, spawned)!, spawned)
    ).toBe(true);
    const edited = draftToUpdateBody(
      { ...parsed, steps: parsed.steps!.slice(0, 1) },
      spawned
    )!;
    expect(edited.task).toMatchObject({ inputs });
  });

  it('creates programs with steps and single agents as before', () => {
    const parsed = draftFromSchedule(program)!;
    expect(draftToCreateBody({ ...parsed, name: '' }).task).toEqual(
      program.task
    );
    expect(draftToCreateBody({ ...parsed, name: '' }).name).toBe(
      'Draft a reply'
    );
    expect(draftToCreateBody(draft()).task).toEqual({
      prompt: '',
      user_prompt: 'Summarize updates',
      mcp_servers: [],
      model: 'anthropic/claude-sonnet-4-5',
    });
  });

  it('turns a single agent routine into a program once a step is added', () => {
    const simple = draftFromSchedule(events)!;
    expect(simple.steps).toBeUndefined();
    const steps = draftSteps(simple);
    expect(withDraftSteps(simple, steps)).toBe(simple);
    const renamed = withDraftSteps(simple, [
      { ...steps[0]!, kind: 'agent', instructions: 'New' } as never,
    ]);
    expect(renamed.prompt).toBe('New');
    expect(renamed.steps).toBeUndefined();
    const added = withDraftSteps(simple, [
      ...steps,
      {
        id: 'x',
        kind: 'code',
        title: 'Create a task',
        summary: '',
        source: 'export async function main() {}',
        knobs: [],
      },
    ]);
    expect(added.steps).toHaveLength(2);
    expect(draftToUpdateBody(added, events)?.task).toMatchObject({
      steps: [
        { type: 'agent', instructions: 'Summarize updates' },
        { type: 'code' },
      ],
    });
  });

  it('keeps instructions stored ahead of the prompt when steps are added', () => {
    const stored = {
      ...events,
      task: { ...(events.task as object), prompt: 'Be brief.' },
    } as ScheduledAction;
    const simple = draftFromSchedule(stored)!;
    expect(simple.prompt).toBe('Summarize updates');
    const steps = draftSteps(simple);
    const renamed = withDraftSteps(simple, [
      { ...steps[0]!, kind: 'agent', instructions: 'New' } as never,
    ]);
    expect(draftToUpdateBody(renamed, stored)?.task).toMatchObject({
      prompt: 'Be brief.',
      user_prompt: 'New',
    });
    const added = withDraftSteps(simple, [
      ...steps,
      {
        id: 'x',
        kind: 'code',
        title: 'Archive it',
        summary: '',
        source: 'export async function main() {}',
        knobs: [],
      },
    ]);
    expect(draftToUpdateBody(added, stored)?.task).toMatchObject({
      steps: [
        { type: 'agent', instructions: 'Be brief.\n\nSummarize updates' },
        { type: 'code' },
      ],
    });
  });
});

describe('operating as the user', () => {
  const program: ScheduledAction = {
    ...events,
    task: {
      steps: [
        {
          type: 'code',
          id: 'post_it',
          title: 'Post it',
          source: 'export async function main() {}',
        },
      ],
    },
  };
  const operating: ScheduledAction = {
    ...program,
    task: {
      steps: [
        {
          type: 'code',
          id: 'post_it',
          title: 'Post it',
          source: 'export async function main() {}',
        },
      ],
      dangerously_operate_as_user: true,
    },
  };

  it('reads the setting, absent meaning off', () => {
    expect(loadedDraft(program).dangerouslyOperateAsUser).toBe(false);
    expect(loadedDraft(operating).dangerouslyOperateAsUser).toBe(true);
  });

  it('leaves the task untouched by edits that do not change it', () => {
    expect(draftToUpdateBody(loadedDraft(program), program)?.task).toBe(
      program.task
    );
    expect(draftToUpdateBody(loadedDraft(operating), operating)?.task).toBe(
      operating.task
    );
    const renamed = draftToUpdateBody(
      { ...loadedDraft(program), name: 'Renamed' },
      program
    );
    expect(renamed?.task).not.toHaveProperty('dangerously_operate_as_user');
    expect(draftToCreateBody(loadedDraft(program)).task).not.toHaveProperty(
      'dangerously_operate_as_user'
    );
  });

  it('turns the setting on and off, and keeps it across other edits', () => {
    const on = draftToUpdateBody(
      { ...loadedDraft(program), dangerouslyOperateAsUser: true },
      program
    )!;
    expect(on.task).toEqual({
      ...(program.task as object),
      dangerously_operate_as_user: true,
    });
    expect(isUnchangedUpdate(on, program)).toBe(false);

    const off = draftToUpdateBody(
      { ...loadedDraft(operating), dangerouslyOperateAsUser: false },
      operating
    )!;
    expect(off.task).toMatchObject({ dangerously_operate_as_user: false });
    expect(isUnchangedUpdate(off, operating)).toBe(false);

    const parsed = loadedDraft(operating);
    const edited = draftToUpdateBody(
      {
        ...parsed,
        steps: parsed.steps!.map((step) =>
          step.kind === 'code' ? { ...step, title: 'Post the summary' } : step
        ),
      },
      operating
    );
    expect(edited?.task).toMatchObject({ dangerously_operate_as_user: true });
    expect(draftToCreateBody(parsed).task).toMatchObject({
      dangerously_operate_as_user: true,
    });
  });
});

describe('descriptions', () => {
  it('keeps a description within what the scheduler stores', () => {
    const draft = {
      ...createEmptyDraft('m'),
      prompt: 'Summarize',
      triggers: [],
    };
    expect(
      validateRoutineDraft({ ...draft, description: 'x'.repeat(1001) })
    ).toMatch(/description under 1,000 characters/);
    expect(
      validateRoutineDraft({ ...draft, description: 'x'.repeat(1000) })
    ).not.toMatch(/description/);
    // A description drafted from a long request fits once clamped.
    expect(clampDescription(`  ${'y'.repeat(1200)}  `)).toHaveLength(1000);
    expect(clampDescription('  Label invoices.  ')).toBe('Label invoices.');
  });
});

describe('routines opened from a template', () => {
  const PLACEHOLDER =
    '<m-document-mention>{"documentId":"missing-1","documentName":"channel","blockName":"missing"}</m-document-mention>';
  const OWN_CHANNEL =
    '<m-document-mention>{"documentId":"channel-mine","documentName":"growth","blockName":"channel"}</m-document-mention>';
  const PROJECT = '00000001-0000-0000-0000-000000000014';
  const OPENED: TemplateDraft = {
    template: {
      id: 'template-1',
      author: 'macro|eric@macro.com',
      name: 'Weekly digest',
      description: '',
      appearance: { color: 'blue' },
      active_count: 2,
      updated_at: '2026-10-20T00:00:00Z',
      version: 3,
    },
    routine: {
      name: 'Weekly digest',
      kind: 'Agent',
      enabled: true,
      run_visibility: 'unlisted',
      trigger: {
        type: 'multiple',
        triggers: [
          {
            type: 'events',
            filters: [
              { events: ['channel.mentioned'], ids: [] },
              {
                events: ['task.property_changed'],
                property: { definitionId: PROJECT, values: [] },
              },
            ],
          },
          { type: 'once', at: '2026-11-01T09:00:00Z' },
        ],
      },
      task: {
        steps: [
          {
            type: 'code',
            id: 'post',
            title: 'Post it',
            source: 'export async function main() {}',
            knobs: [
              {
                type: 'entity',
                name: 'channel',
                label: 'Channel to post in',
                entity_types: ['channel'],
                value: null,
              },
            ],
          },
          {
            type: 'agent',
            agent: { bot_id: '' },
            instructions: `Post it in ${PLACEHOLDER}.`,
          },
        ],
      },
    },
    references: [
      {
        at: { part: 'knob', step: 'post', knob: 'channel' },
        kind: 'channel',
        label: 'Channel to post in',
        state: 'needs_pick',
      },
      {
        at: { part: 'mention', step: 1, id: 'missing-1' },
        kind: 'channel',
        label: 'channel',
        state: 'needs_pick',
      },
      {
        at: { part: 'trigger_scope', filter: 0 },
        kind: 'channel',
        label: 'Channels it watches',
        state: 'needs_pick',
      },
      {
        at: { part: 'trigger_property', filter: 1 },
        kind: 'property',
        label: 'Task property',
        state: 'needs_pick',
      },
      {
        at: { part: 'once', trigger: 0 },
        kind: 'time',
        label: 'When it runs',
        state: 'needs_pick',
      },
      {
        at: { part: 'agent', step: 1 },
        kind: 'agent',
        label: 'Agent',
        state: 'needs_pick',
      },
    ],
  };
  const NOW = new Date('2026-12-03T00:00:00Z');

  function opened(): ScheduleDraft {
    const draft = draftFromTemplateDraft(OPENED);
    if (!draft) throw new Error('The template has no draft');
    return draft;
  }

  /** Each missing value of the fixture, filled in by the viewer. */
  const FILLS: Record<string, (draft: ScheduleDraft) => ScheduleDraft> = {
    knob: (draft) =>
      withNewDraftSteps(
        draft,
        draftSteps(draft).map((step) =>
          step.kind === 'code'
            ? {
                ...step,
                knobs: withKnobValue(step.knobs, 'channel', {
                  type: 'channel',
                  id: 'channel-mine',
                }),
              }
            : step
        )
      ),
    mention: (draft) =>
      withNewDraftSteps(
        draft,
        draftSteps(draft).map((step) =>
          step.kind === 'agent'
            ? {
                ...step,
                instructions: step.instructions.replace(
                  PLACEHOLDER,
                  OWN_CHANNEL
                ),
              }
            : step
        )
      ),
    trigger_scope: (draft) => ({
      ...draft,
      triggers: draft.triggers?.map((trigger) =>
        trigger.kind === 'event' && !trigger.property
          ? { ...trigger, ids: ['0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02'] }
          : trigger
      ),
    }),
    trigger_property: (draft) => ({
      ...draft,
      triggers: draft.triggers?.map((trigger) =>
        trigger.kind === 'event' && trigger.property
          ? {
              ...trigger,
              property: {
                ...trigger.property,
                values: ['0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a04'],
              },
            }
          : trigger
      ),
    }),
    agent: (draft) =>
      withNewDraftSteps(
        draft,
        draftSteps(draft).map((step) =>
          step.kind === 'agent'
            ? {
                ...step,
                target: {
                  kind: 'agent',
                  agentId: '0195a096-3d24-7000-8000-000000000001',
                },
              }
            : step
        )
      ),
    once: (draft) => ({
      ...draft,
      triggers: draft.triggers?.map((trigger) =>
        trigger.kind === 'schedule'
          ? { ...trigger, onceAt: '2026-12-10T09:00:00.000Z' }
          : trigger
      ),
    }),
  };

  it('carries the template, so creating it activates the template', () => {
    const draft = opened();
    expect(draft.template?.id).toBe('template-1');
    expect(draft.template?.author).toBe('macro|eric@macro.com');
    // Each event filter's reference is tied to the draft trigger it became.
    const events = (draft.triggers ?? []).filter(
      (trigger) => trigger.kind === 'event'
    );
    expect(
      draft.template?.references.flatMap((reference) =>
        reference.at.part === 'trigger_scope' ||
        reference.at.part === 'trigger_property'
          ? [reference.at.trigger]
          : []
      )
    ).toEqual(events.map((trigger) => trigger.id));
    expect(draft.appearance).toEqual({ color: 'blue' });
  });

  it('needs every value it couldn’t fill in, each in its own field', () => {
    const review = templateReview(opened(), NOW);
    expect(
      review?.missing.map((value) => value.reference.at.part).sort()
    ).toEqual([
      'agent',
      'knob',
      'mention',
      'once',
      'trigger_property',
      'trigger_scope',
    ]);
    expect(review?.knobs).toEqual(['post:channel']);
    expect(review?.agents).toHaveLength(1);
    expect(review?.triggers).toHaveLength(3);
  });

  for (const part of Object.keys(FILLS)) {
    it(`still needs the rest once ${part} is filled in`, () => {
      const fill = FILLS[part];
      if (!fill) throw new Error(part);
      const review = templateReview(fill(opened()), NOW);
      expect(review?.missing).toHaveLength(5);
      expect(
        review?.missing.map((value) => value.reference.at.part)
      ).not.toContain(part);
    });
  }

  it('keeps a project filter required after another trigger is removed', () => {
    const draft = opened();
    const withoutScope = {
      ...draft,
      triggers: draft.triggers?.filter(
        (trigger) => trigger.kind !== 'event' || trigger.property
      ),
    };
    expect(
      templateReview(withoutScope, NOW)?.missing.map(
        (value) => value.reference.at.part
      )
    ).toContain('trigger_property');
  });

  it('keeps an agent required once its step is the routine’s only one', () => {
    const draft = opened();
    const alone = withNewDraftSteps(
      draft,
      draftSteps(draft).filter((step) => step.kind === 'agent')
    );
    expect(alone.steps).toBeUndefined();
    expect(templateReview(alone, NOW)?.agents).toHaveLength(1);
  });

  it('can be created once every missing value is filled in', () => {
    const filled = Object.values(FILLS).reduce(
      (draft, fill) => fill(draft),
      opened()
    );
    expect(templateReview(filled, NOW)?.missing).toEqual([]);
    expect(validateRoutineDraft(filled, true)).toBeNull();
    const body = JSON.stringify(draftToCreateBody(filled));
    expect(body).toContain('channel-mine');
    expect(body).not.toContain('"blockName":"missing"');
  });

  it('activates the template version the draft was built from', () => {
    const filled = Object.values(FILLS).reduce(
      (draft, fill) => fill(draft),
      opened()
    );
    const draft = filled.template && { ...filled, template: filled.template };
    if (!draft) throw new Error('The draft has no template');
    // A version shared while the page was open stays an update to offer.
    expect(draftToActivation(draft)).toMatchObject({
      templateId: 'template-1',
      version: 3,
    });
  });

  it('never posts a placeholder for an item to pick', () => {
    expect(() => draftToCreateBody(opened())).toThrow(MissingMentionError);
  });
});

describe('one of the author’s items in several places', () => {
  const DOC =
    '<m-document-mention>{"documentId":"doc-private","documentName":"Board notes","blockName":"md"}</m-document-mention>';
  const NOW = new Date('2026-12-03T00:00:00Z');
  const CHANNEL_ID = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a01';
  const OWN_CHANNEL = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02';

  function opened(): ScheduleDraft {
    const draft = draftFromTemplateDraft(
      templateDraftFor({
        template: {
          id: 'template-1',
          author: 'macro|eric@macro.com',
          name: 'Digest',
          description: '',
          active_count: 0,
          created_at: '2026-10-20T00:00:00Z',
          updated_at: '2026-10-20T00:00:00Z',
          version: 1,
          appearance: {},
          trigger: {
            type: 'events',
            filters: [{ events: ['channel.mentioned'], ids: [CHANNEL_ID] }],
          },
          task: {
            steps: [
              {
                type: 'code',
                id: 'post',
                title: 'Post it',
                source: 'export async function main() {}',
                knobs: [
                  {
                    type: 'entity',
                    name: 'plan',
                    label: 'Plan',
                    entity_types: ['document'],
                    value: { type: 'document', id: 'doc-private' },
                  },
                  {
                    type: 'entity',
                    name: 'channel',
                    label: 'Channel',
                    entity_types: ['channel'],
                    value: { type: 'channel', id: CHANNEL_ID },
                  },
                  // The same id as another kind: a value of its own.
                  {
                    type: 'entity',
                    name: 'folder',
                    label: 'Folder',
                    entity_types: ['project'],
                    value: { type: 'project', id: 'doc-private' },
                  },
                ],
              },
              { type: 'agent', model: 'model', instructions: `Read ${DOC}` },
            ],
          },
          variables: [],
        },
        viewer: {
          userId: 'macro|jun@macro.com',
          email: 'jun@macro.com',
          timezone: 'UTC',
        },
        access: new Map([
          ['doc-private', false],
          [CHANNEL_ID, false],
        ]),
        agents: new Set(),
        now: NOW,
      })
    );
    if (!draft) throw new Error('The template has no draft');
    return draft;
  }

  const pickKnob = (draft: ScheduleDraft, name: string, value: KnobEntity) =>
    withNewDraftSteps(
      draft,
      draftSteps(draft).map((step) =>
        step.kind === 'code'
          ? { ...step, knobs: withKnobValue(step.knobs, name, value) }
          : step
      )
    );

  it('is one value to fill in, shown in every place', () => {
    const missing = templateReview(opened(), NOW)?.missing ?? [];
    expect(missing.map((value) => value.fields.length)).toEqual([2, 2, 1]);
    expect(templateReview(opened(), NOW)?.asked).toBe(3);
  });

  it('fills every place once it is picked in one', () => {
    const draft = opened();
    const picked = withPickedItemsShared(
      draft,
      pickKnob(draft, 'plan', { type: 'document', id: 'doc-mine' }),
      NOW
    );
    const instructions = draftSteps(picked).find(
      (step) => step.kind === 'agent'
    );
    expect(instructions?.kind === 'agent' && instructions.instructions).toBe(
      'Read <m-document-mention>{"documentId":"doc-mine","documentName":"","blockName":"md"}</m-document-mention>'
    );
    // The folder of the same id stays the viewer's to pick.
    expect(templateReview(picked, NOW)?.missing).toHaveLength(2);

    const scoped = {
      ...picked,
      triggers: picked.triggers?.map((trigger) =>
        trigger.kind === 'event' ? { ...trigger, ids: [OWN_CHANNEL] } : trigger
      ),
    };
    const shared = withPickedItemsShared(picked, scoped, NOW);
    const channel = codeSteps(draftSteps(shared))[0]?.knobs.find(
      (knob) => knob.name === 'channel'
    );
    expect(channel?.value).toEqual({ type: 'channel', id: OWN_CHANNEL });
    expect(
      templateReview(shared, NOW)?.missing.map((value) => value.reference.label)
    ).toEqual(['Folder']);
  });
});

describe('an item picked for a group of another kind', () => {
  it('fills nothing else, and a PDF in two places is one value', () => {
    const PDF =
      '<m-document-mention>{"documentId":"pdf-private","documentName":"Board deck","blockName":"pdf"}</m-document-mention>';
    const NOW = new Date('2026-12-03T00:00:00Z');
    const draft = draftFromTemplateDraft(
      templateDraftFor({
        template: {
          id: 'template-1',
          author: 'macro|eric@macro.com',
          name: 'Digest',
          description: '',
          active_count: 0,
          created_at: '2026-10-20T00:00:00Z',
          updated_at: '2026-10-20T00:00:00Z',
          version: 1,
          appearance: {},
          trigger: { type: 'cron', schedule: '0 0 9 * * 2', timezone: 'UTC' },
          task: {
            steps: [
              {
                type: 'code',
                id: 'post',
                title: 'Post it',
                source: 'export async function main() {}',
                knobs: [
                  {
                    type: 'entity',
                    name: 'source',
                    label: 'Source',
                    entity_types: ['document', 'task'],
                    value: { type: 'document', id: 'pdf-private' },
                  },
                ],
              },
              { type: 'agent', model: 'model', instructions: `Read ${PDF}` },
            ],
          },
          variables: [],
        },
        viewer: {
          userId: 'macro|jun@macro.com',
          email: 'jun@macro.com',
          timezone: 'UTC',
        },
        access: new Map([['pdf-private', false]]),
        agents: new Set(),
        now: NOW,
      })
    );
    if (!draft) throw new Error('The template has no draft');
    expect(templateReview(draft, NOW)?.missing).toHaveLength(1);

    // A task picked where the author had a document doesn't become a
    // document mention.
    const picked = withPickedItemsShared(
      draft,
      withNewDraftSteps(
        draft,
        draftSteps(draft).map((step) =>
          step.kind === 'code'
            ? {
                ...step,
                knobs: withKnobValue(step.knobs, 'source', {
                  type: 'task',
                  id: 'task-mine',
                }),
              }
            : step
        )
      ),
      NOW
    );
    expect(
      templateReview(picked, NOW)?.missing.map(
        (value) => value.reference.at.part
      )
    ).toEqual(['mention']);
  });
});

describe('templates with several one-off times', () => {
  it('needs each past time once', () => {
    const draft = draftFromTemplateDraft(
      templateDraftFor({
        template: {
          id: 'template-1',
          author: 'macro|eric@macro.com',
          name: 'Kickoffs',
          description: '',
          active_count: 0,
          created_at: '2026-10-20T00:00:00Z',
          updated_at: '2026-10-20T00:00:00Z',
          version: 1,
          appearance: {},
          trigger: {
            type: 'multiple',
            triggers: [
              { type: 'once', at: '2026-11-01T09:00:00Z' },
              { type: 'once', at: '2026-11-02T09:00:00Z' },
            ],
          },
          task: { model: 'model', prompt: '', user_prompt: 'Kick off' },
          variables: [],
        },
        viewer: {
          userId: 'macro|jun@macro.com',
          email: 'jun@macro.com',
          timezone: 'UTC',
        },
        access: new Map(),
        agents: new Set(),
        now: new Date('2026-12-03T00:00:00Z'),
      })
    );
    if (!draft) throw new Error('The template has no draft');
    const missing = templateReview(
      draft,
      new Date('2026-12-03T00:00:00Z')
    )?.missing;
    expect(missing).toHaveLength(2);
    expect(new Set(missing?.map((value) => value.field)).size).toBe(2);
  });
});

describe('templateItems', () => {
  it('lists every item of the author’s a template names, once', () => {
    expect(
      templateItems({
        id: 'template-1',
        author: 'macro|eric@macro.com',
        name: 'Weekly digest',
        description: '',
        active_count: 0,
        created_at: '2026-10-20T00:00:00Z',
        updated_at: '2026-10-20T00:00:00Z',
        version: 1,
        appearance: {},
        trigger: {
          type: 'multiple',
          triggers: [
            {
              type: 'events',
              filters: [
                { events: ['channel.mentioned'], ids: ['channel-1'] },
                {
                  events: ['task.property_changed'],
                  property: {
                    definitionId: '00000001-0000-0000-0000-000000000014',
                    values: ['project-1'],
                  },
                },
              ],
            },
          ],
        },
        task: {
          steps: [
            {
              type: 'code',
              id: 'post',
              title: 'Post it',
              source: 'export async function main() {}',
              knobs: [
                {
                  type: 'entity',
                  name: 'plan',
                  label: 'Plan',
                  entity_types: ['document'],
                  value: { type: 'document', id: 'doc-1' },
                },
                {
                  type: 'entity',
                  name: 'person',
                  label: 'Person',
                  entity_types: ['user'],
                  value: { type: 'user', id: 'macro|eric@macro.com' },
                },
              ],
            },
          ],
        },
        variables: [
          {
            kind: 'item',
            id: 'channel-1',
            block_name: 'channel',
            label: 'launch',
            fill: 'shared',
          },
        ],
      })
    ).toEqual([
      { id: 'channel-1', blockName: 'channel' },
      { id: 'doc-1', blockName: 'md' },
      { id: 'project-1', blockName: 'initiative' },
    ]);
  });
});

describe('a routine brought up to its template’s new version', () => {
  const AUTHOR = 'macro|ana@example.com';
  const OWNER = 'macro|sam@example.com';
  const OWN_CHANNEL = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02';
  const AUTHOR_CHANNEL = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a01';
  const AUTHOR_PROJECT = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a03';
  const OWN_AGENT = '0195a096-3d24-7000-8000-000000000002';
  const AUTHOR_AGENT = '0195a096-3d24-7000-8000-000000000001';
  const PROJECT = '00000001-0000-0000-0000-000000000014';
  const NOW = new Date('2026-12-03T00:00:00Z');

  /** The template as the owner's routine took it. */
  const PREVIOUS: RoutineTemplate = {
    id: 'template-1',
    author: AUTHOR,
    name: 'Launch digest',
    description: 'Gathers launch updates.',
    active_count: 3,
    created_at: '2026-11-01T00:00:00Z',
    updated_at: '2026-11-01T00:00:00Z',
    version: 1,
    appearance: {},
    variables: [],
    trigger: {
      type: 'multiple',
      triggers: [
        { type: 'cron', schedule: '0 0 9 * * 2', timezone: 'Europe/Madrid' },
        {
          type: 'events',
          filters: [{ events: ['channel.mentioned'], ids: [AUTHOR_CHANNEL] }],
        },
      ],
    },
    task: {
      steps: [
        {
          type: 'code',
          id: 'gather',
          title: 'Gather updates',
          source: 'export async function main() {}',
          knobs: [
            {
              type: 'entity',
              name: 'channel',
              label: 'Launch channel',
              entity_types: ['channel'],
              value: { type: 'channel', id: 'channel-author' },
            },
            { type: 'number', name: 'days', label: 'Days', value: 7 },
            { type: 'number', name: 'minLength', label: 'Shortest', value: 40 },
          ],
        },
        {
          type: 'agent',
          agent: { bot_id: AUTHOR_AGENT },
          instructions: 'Write a digest.',
        },
      ],
    },
  };

  /**
   * The new version: a knob dropped, a document knob and a project trigger
   * added, and the code changed; the Ask AI step's instructions are as before.
   */
  const TEMPLATE: RoutineTemplate = {
    ...PREVIOUS,
    description: 'Gathers launch updates and the plan.',
    updated_at: '2026-12-01T00:00:00Z',
    version: 2,
    trigger: {
      type: 'multiple',
      triggers: [
        { type: 'cron', schedule: '0 0 9 * * 2', timezone: 'Europe/Madrid' },
        {
          type: 'events',
          filters: [
            { events: ['channel.mentioned'], ids: [AUTHOR_CHANNEL] },
            {
              events: ['task.property_changed'],
              property: { definitionId: PROJECT, values: [AUTHOR_PROJECT] },
            },
          ],
        },
      ],
    },
    task: {
      steps: [
        {
          type: 'code',
          id: 'gather',
          title: 'Gather updates and the plan',
          source: 'export async function main() { return 2; }',
          knobs: [
            {
              type: 'entity',
              name: 'channel',
              label: 'Launch channel',
              entity_types: ['channel'],
              value: { type: 'channel', id: 'channel-author' },
            },
            { type: 'number', name: 'days', label: 'Days', value: 7 },
            {
              type: 'entity',
              name: 'plan',
              label: 'Launch plan',
              entity_types: ['document'],
              value: { type: 'document', id: 'doc-author' },
            },
          ],
        },
        {
          type: 'agent',
          agent: { bot_id: AUTHOR_AGENT },
          instructions: 'Write a digest.',
        },
      ],
    },
  };

  /** The owner's routine: their channel, days, agent, schedule and name. */
  const ROUTINE: ScheduledAction = {
    id: 'routine-1',
    owner: OWNER,
    name: 'My launch digest',
    kind: 'Agent',
    enabled: true,
    run_visibility: 'listed',
    created_at: '2026-11-02T00:00:00Z',
    updated_at: '2026-11-02T00:00:00Z',
    configuration_revision: 4,
    template_id: 'template-1',
    description: 'Gathers launch updates.',
    trigger: {
      type: 'multiple',
      // The owner moved the channel trigger first.
      triggers: [
        {
          type: 'events',
          filters: [{ events: ['channel.mentioned'], ids: [OWN_CHANNEL] }],
        },
        {
          type: 'cron',
          schedule: '0 30 8 * * 3',
          timezone: 'America/Chicago',
        },
      ],
    },
    task: {
      steps: [
        {
          type: 'code',
          id: 'gather',
          title: 'Gather updates',
          source: 'export async function main() {}',
          knobs: [
            {
              type: 'entity',
              name: 'channel',
              label: 'Launch channel',
              entity_types: ['channel'],
              value: { type: 'channel', id: 'channel-own' },
            },
            { type: 'number', name: 'days', label: 'Days', value: 14 },
            { type: 'number', name: 'minLength', label: 'Shortest', value: 10 },
          ],
        },
        {
          type: 'agent',
          agent: { bot_id: OWN_AGENT },
          instructions: 'Write my digest, short.',
        },
      ],
    },
  };

  function updated(
    template: RoutineTemplate,
    previous: RoutineTemplate | null
  ): ScheduleDraft {
    const draft = draftFromTemplateUpdate({
      routine: ROUTINE,
      opened: templateDraftFor({
        template,
        viewer: {
          userId: OWNER,
          email: 'sam@example.com',
          timezone: 'America/New_York',
        },
        // The owner can't open the author's items, nor run their agent.
        access: new Map([
          ['channel-author', false],
          ['doc-author', false],
          [AUTHOR_CHANNEL, false],
          [AUTHOR_PROJECT, false],
        ]),
        agents: new Set([OWN_AGENT]),
        now: NOW,
      }),
      template,
      previous,
      version: 2,
      now: NOW,
    });
    if (!draft) throw new Error('The update has no draft');
    return draft;
  }

  function codeStep(draft: ScheduleDraft) {
    const step = draftSteps(draft).find((step) => step.kind === 'code');
    if (step?.kind !== 'code') throw new Error('No code step');
    return step;
  }

  it('keeps the owner’s values wherever the new version has the same slot', () => {
    const draft = updated(TEMPLATE, PREVIOUS);
    expect(draft.id).toBe('routine-1');
    expect(draft.name).toBe('My launch digest');
    expect(draft.runVisibility).toBe('listed');
    expect(draft.template).toMatchObject({ id: 'template-1', version: 2 });

    const code = codeStep(draft);
    expect(code.source).toBe('export async function main() { return 2; }');
    expect(code.knobs.map((knob) => [knob.name, knob.value])).toEqual([
      ['channel', { type: 'channel', id: 'channel-own' }],
      ['days', 14],
      ['plan', null],
    ]);

    const agent = draftSteps(draft).find((step) => step.kind === 'agent');
    expect(agent).toMatchObject({
      target: { kind: 'agent', agentId: OWN_AGENT },
      // The author didn't change them, so the owner's edit stays.
      instructions: 'Write my digest, short.',
    });

    // The owner's triggers in their order, then the one the update adds.
    const [channel, schedule, project] = draft.triggers ?? [];
    expect(schedule).toMatchObject({
      kind: 'schedule',
      timezone: 'America/Chicago',
      time: '08:30',
    });
    expect(channel).toMatchObject({ kind: 'event', ids: [OWN_CHANNEL] });
    expect(project).toMatchObject({
      kind: 'event',
      property: { definitionId: PROJECT, values: [] },
    });
    // The author changed the description, so the update brings theirs.
    expect(draft.description).toBe('Gathers launch updates and the plan.');
  });

  it('requires what the new version adds and couldn’t fill in, and nothing the owner had', () => {
    const review = templateReview(updated(TEMPLATE, PREVIOUS), NOW);
    expect(
      review?.missing.map((value) => value.reference.at.part).sort()
    ).toEqual(['knob', 'trigger_property']);
    expect(review?.knobs).toEqual(['gather:plan']);
  });

  it('fills a place the update adds for an item the owner picked once', () => {
    // The new version also posts in the channel its trigger watches.
    const announcing: RoutineTemplate = {
      ...TEMPLATE,
      task: {
        steps: [
          ...('steps' in TEMPLATE.task
            ? TEMPLATE.task.steps.map((step) =>
                step.type === 'code'
                  ? {
                      ...step,
                      knobs: [
                        ...(step.knobs ?? []),
                        {
                          type: 'entity' as const,
                          name: 'announce',
                          label: 'Announce in',
                          entity_types: ['channel' as const],
                          value: {
                            type: 'channel' as const,
                            id: AUTHOR_CHANNEL,
                          },
                        },
                      ],
                    }
                  : step
              )
            : []),
        ],
      },
    };
    const draft = updated(announcing, PREVIOUS);
    expect(
      codeStep(draft).knobs.find((knob) => knob.name === 'announce')?.value
    ).toEqual({ type: 'channel', id: OWN_CHANNEL });
    expect(
      templateReview(draft, NOW)
        ?.missing.map((value) => value.reference.at.part)
        .sort()
    ).toEqual(['knob', 'trigger_property']);
  });

  it('takes the new instructions when the author changed them, or nothing says', () => {
    const rewritten: RoutineTemplate = {
      ...TEMPLATE,
      task: {
        steps: [
          ...('steps' in TEMPLATE.task ? TEMPLATE.task.steps.slice(0, 1) : []),
          {
            type: 'agent',
            agent: { bot_id: AUTHOR_AGENT },
            instructions: 'Write a digest with a risks section.',
          },
        ],
      },
    };
    for (const draft of [
      updated(rewritten, PREVIOUS),
      updated(TEMPLATE, null),
    ]) {
      const agent = draftSteps(draft).find((step) => step.kind === 'agent');
      expect(agent).toMatchObject({
        target: { kind: 'agent', agentId: OWN_AGENT },
      });
      expect(agent?.kind === 'agent' && agent.instructions).not.toBe(
        'Write my digest, short.'
      );
    }
  });

  it('saves over the owner’s routine without the slots the new version dropped', () => {
    const draft = updated(TEMPLATE, PREVIOUS);
    const filled: ScheduleDraft = {
      ...draft,
      steps: draft.steps?.map((step) =>
        step.kind === 'code'
          ? {
              ...step,
              knobs: withKnobValue(step.knobs, 'plan', {
                type: 'document',
                id: 'doc-own',
              }),
            }
          : step
      ),
      triggers: draft.triggers?.map((trigger) =>
        trigger.kind === 'event' && trigger.property
          ? {
              ...trigger,
              property: { ...trigger.property, values: [OWN_CHANNEL] },
            }
          : trigger
      ),
    };
    expect(templateReview(filled, NOW)?.missing).toEqual([]);
    const body = draftToTemplateUpdateBody(filled, ROUTINE);
    expect(body.name).toBe('My launch digest');
    const posted = JSON.stringify(body);
    expect(posted).toContain('doc-own');
    expect(posted).toContain('channel-own');
    expect(posted).toContain('America/Chicago');
    expect(posted).not.toContain('minLength');
    expect(posted).not.toContain('channel-author');
  });
});
