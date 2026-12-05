import type { RoutineTemplate } from '@service-scheduled-action/generated/schemas';
import { describe, expect, it } from 'vitest';
import { createEmptyDraft } from './routine-draft';
import { extractTemplateVariables, templateShareBody } from './template';
import { templateDraftFor, templateOpenState } from './template-draft';

const AUTHOR =
  '<m-user-mention>{"userId":"macro|eric@macro.com","email":"eric@macro.com","displayName":"Eric"}</m-user-mention>';
const TEAMMATE =
  '<m-user-mention>{"userId":"macro|priya@macro.com","email":"priya@macro.com","displayName":"Priya Shah"}</m-user-mention>';
const CHANNEL =
  '<m-document-mention>{"documentId":"channel-1","documentName":"customer-success","blockName":"channel"}</m-document-mention>';
const DOC =
  '<m-document-mention>{"documentId":"doc-1","documentName":"Acme account","blockName":"md"}</m-document-mention>';

const PROMPT = `Post the digest to ${CHANNEL}. Pull renewal dates from ${DOC}. Assign follow-ups to ${TEAMMATE} and DM ${AUTHOR} a summary. Repeat in ${CHANNEL}.`;

const CRON = {
  type: 'cron' as const,
  schedule: '0 0 9 * * 2',
  timezone: 'America/Los_Angeles',
};

const ACTIVATOR = {
  userId: 'macro|jun@macro.com',
  email: 'jun@macro.com',
  displayName: 'Jun',
  timezone: 'America/New_York',
};

describe('extractTemplateVariables', () => {
  it('fills the author and time zone as the activator and keeps other references', () => {
    expect(
      extractTemplateVariables({
        texts: [PROMPT],
        timezone: CRON.timezone,
        authorId: 'macro|eric@macro.com',
      })
    ).toEqual([
      {
        kind: 'item',
        id: 'channel-1',
        block_name: 'channel',
        label: 'customer-success',
        fill: 'shared',
      },
      {
        kind: 'item',
        id: 'doc-1',
        block_name: 'md',
        label: 'Acme account',
        fill: 'shared',
      },
      {
        kind: 'user',
        id: 'macro|priya@macro.com',
        label: 'Priya Shah',
        fill: 'shared',
      },
      {
        kind: 'user',
        id: 'macro|eric@macro.com',
        label: 'Eric',
        fill: 'activator',
      },
      { kind: 'time_zone', timezone: 'America/Los_Angeles', fill: 'activator' },
    ]);
  });

  it('has no time zone for event-only routines', () => {
    expect(
      extractTemplateVariables({
        texts: ['Summarize it'],
        timezone: undefined,
        authorId: 'macro|eric@macro.com',
      })
    ).toEqual([]);
  });
});

describe('templateDraftFor', () => {
  const TEMPLATE: RoutineTemplate = {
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
        CRON,
        {
          type: 'events',
          filters: [
            { events: ['channel.mentioned'], ids: ['channel-private'] },
          ],
        },
        { type: 'once', at: '2026-01-01T09:00:00Z' },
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
              value: { type: 'channel', id: 'channel-private' },
            },
            {
              type: 'entity',
              name: 'person',
              label: 'Who to tell',
              entity_types: ['user'],
              value: { type: 'user', id: 'macro|eric@macro.com' },
            },
            { type: 'text', name: 'label', label: 'Label', value: 'Invoices' },
          ],
        },
        { type: 'agent', model: 'model', instructions: PROMPT },
      ],
    },
    variables: [],
  };

  it('fills the author as the viewer and empties what the viewer cannot use', () => {
    const opened = templateDraftFor({
      template: TEMPLATE,
      viewer: ACTIVATOR,
      agents: new Set(),
      access: new Map([
        ['channel-private', false],
        ['channel-1', true],
        ['doc-1', false],
      ]),
      now: new Date('2026-12-03T00:00:00Z'),
    });
    expect(opened.routine.trigger).toEqual({
      type: 'multiple',
      triggers: [
        { ...CRON, timezone: 'America/New_York' },
        {
          type: 'events',
          filters: [{ events: ['channel.mentioned'], ids: [] }],
        },
        { type: 'once', at: '2026-01-01T09:00:00Z' },
      ],
    });
    expect(opened.routine.task).toEqual({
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
            {
              type: 'entity',
              name: 'person',
              label: 'Who to tell',
              entity_types: ['user'],
              value: { type: 'user', id: 'macro|jun@macro.com' },
            },
            { type: 'text', name: 'label', label: 'Label', value: 'Invoices' },
          ],
        },
        {
          type: 'agent',
          model: 'model',
          instructions: `Post the digest to ${CHANNEL}. Pull renewal dates from <m-document-mention>{"documentId":"missing-1","documentName":"document","blockName":"missing"}</m-document-mention>. Assign follow-ups to ${TEAMMATE} and DM <m-user-mention>{"userId":"macro|jun@macro.com","email":"jun@macro.com","displayName":"Jun"}</m-user-mention> a summary. Repeat in ${CHANNEL}.`,
        },
      ],
    });
    expect(
      opened.references.map((reference) => [
        reference.at.part,
        reference.label,
        reference.state,
      ])
    ).toEqual([
      ['knob', 'Channel to post in', 'needs_pick'],
      ['knob', 'Who to tell', 'yours'],
      ['mention', 'customer-success', 'suggested'],
      // Named by its kind only, never the author's item.
      ['mention', 'document', 'needs_pick'],
      ['mention', 'Priya Shah', 'suggested'],
      ['mention', 'Eric', 'yours'],
      ['time_zone', 'America/New_York', 'yours'],
      ['trigger_scope', 'channel', 'needs_pick'],
      ['once', 'time', 'needs_pick'],
    ]);
  });

  it('keeps the author’s items the viewer can open', () => {
    const opened = templateDraftFor({
      template: TEMPLATE,
      viewer: ACTIVATOR,
      agents: new Set(),
      access: new Map([['channel-private', true]]),
      now: new Date('2025-12-03T00:00:00Z'),
    });
    expect(
      opened.references
        .filter((reference) => reference.state === 'needs_pick')
        .map((reference) => reference.at.part)
    ).toEqual([]);
    expect(opened.routine.task).toMatchObject({
      steps: [
        {
          knobs: [
            {
              name: 'channel',
              value: { type: 'channel', id: 'channel-private' },
            },
            { name: 'person' },
            { name: 'label', value: 'Invoices' },
          ],
        },
        { type: 'agent' },
      ],
    });
  });

  it('keeps an Ask AI step’s agent only when the viewer can run it', () => {
    const onAgent = {
      ...TEMPLATE,
      task: {
        steps: [
          {
            type: 'agent' as const,
            agent: { bot_id: '0195a096-3d24-7000-8000-000000000009' },
            model: 'override',
            instructions: 'Reply in the thread.',
          },
        ],
      },
    };
    const open = (agents: ReadonlySet<string>) =>
      templateDraftFor({
        template: onAgent,
        viewer: ACTIVATOR,
        access: new Map(),
        agents,
        now: new Date('2026-12-03T00:00:00Z'),
      });

    const missing = open(new Set());
    expect(missing.routine.task).toEqual({
      steps: [
        {
          type: 'agent',
          agent: { bot_id: '' },
          instructions: 'Reply in the thread.',
        },
      ],
    });
    expect(
      missing.references.find((reference) => reference.at.part === 'agent')
        ?.state
    ).toBe('needs_pick');

    const kept = open(new Set(['0195a096-3d24-7000-8000-000000000009']));
    expect(kept.routine.task).toEqual(onAgent.task);
    expect(
      kept.references.find((reference) => reference.at.part === 'agent')?.state
    ).toBe('suggested');
  });

  it('gives a code step saved without an id one its knobs are found by', () => {
    const opened = templateDraftFor({
      template: {
        ...TEMPLATE,
        task: {
          steps: [
            {
              type: 'code',
              title: 'Post it',
              source: 'export async function main() {}',
              knobs: [
                {
                  type: 'entity',
                  name: 'channel',
                  label: 'Channel',
                  entity_types: ['channel'],
                  value: { type: 'channel', id: 'channel-private' },
                },
              ],
            },
          ],
        },
      },
      viewer: ACTIVATOR,
      access: new Map([['channel-private', false]]),
      agents: new Set(),
      now: new Date('2026-12-03T00:00:00Z'),
    });
    expect(opened.routine.task).toMatchObject({ steps: [{ id: 'step_1' }] });
    expect(
      opened.references.find((item) => item.at.part === 'knob')?.at
    ).toEqual({ part: 'knob', step: 'step_1', knob: 'channel' });
  });

  it('opens only once the template and every lookup have answered', () => {
    const answered = {
      template: TEMPLATE,
      viewer: ACTIVATOR,
      access: new Map(),
      agents: new Set<string>(),
      draft: undefined,
    };
    expect(templateOpenState({ ...answered, agents: 'pending' })).toBe(
      'loading'
    );
    expect(templateOpenState({ ...answered, access: undefined })).toBe(
      'loading'
    );
    expect(templateOpenState(answered)).toBe('cannot_open');
    expect(
      templateOpenState({ ...answered, agents: 'failed', draft: {} })
    ).toBe('ready');
  });

  it('needs a project filter picked again when the viewer can open none of its projects', () => {
    const opened = templateDraftFor({
      template: {
        ...TEMPLATE,
        trigger: {
          type: 'events',
          filters: [
            {
              events: ['task.property_changed'],
              property: {
                definitionId: '00000001-0000-0000-0000-000000000014',
                values: ['project-private'],
              },
            },
          ],
        },
      },
      viewer: ACTIVATOR,
      agents: new Set(),
      access: new Map([['project-private', false]]),
      now: new Date('2026-12-03T00:00:00Z'),
    });
    expect(opened.routine.trigger).toEqual({
      type: 'events',
      filters: [
        {
          events: ['task.property_changed'],
          property: {
            definitionId: '00000001-0000-0000-0000-000000000014',
            values: [],
          },
        },
      ],
    });
    expect(
      opened.references.find(
        (reference) => reference.at.part === 'trigger_property'
      )?.state
    ).toBe('needs_pick');
  });
});

describe('templateShareBody', () => {
  it('shares references from the Ask AI step’s text', () => {
    const draft = {
      ...createEmptyDraft(''),
      triggers: [
        {
          id: 'tasks',
          kind: 'event' as const,
          events: ['task.created' as const],
        },
      ],
      steps: [
        {
          id: 'label',
          kind: 'code' as const,
          title: 'Label it',
          summary: '',
          source: 'export async function main() {}',
          knobs: [],
        },
        {
          id: 'tell',
          kind: 'agent' as const,
          target: { kind: 'model' as const, model: 'model' },
          instructions: `Tell ${AUTHOR}, cc ${TEAMMATE}`,
        },
      ],
    };
    expect(
      templateShareBody({
        draft,
        authorId: 'macro|eric@macro.com',
        shared: null,
      }).variables
    ).toEqual([
      {
        kind: 'user',
        id: 'macro|eric@macro.com',
        label: 'Eric',
        fill: 'activator',
      },
      {
        kind: 'user',
        id: 'macro|priya@macro.com',
        label: 'Priya Shah',
        fill: 'shared',
      },
    ]);
  });

  it('keeps the shared template’s fills and description for references the routine still has', () => {
    const draft = {
      ...createEmptyDraft(''),
      target: { kind: 'agent' as const, agentId: 'agent-1' },
    };
    expect(
      templateShareBody({
        draft: { ...draft, prompt: PROMPT, timezone: CRON.timezone },
        authorId: 'macro|eric@macro.com',
        shared: {
          active_count: 2,
          appearance: { icon: null, color: null },
          author: 'macro|eric@macro.com',
          created_at: '2026-10-01T00:00:00Z',
          description: 'Weekly renewals digest',
          id: 'routine-1',
          name: 'Renewals',
          task: { prompt: '', user_prompt: PROMPT, model: 'model' },
          trigger: CRON,
          updated_at: '2026-10-01T00:00:00Z',
          version: 1,
          variables: [
            {
              kind: 'item',
              id: 'doc-1',
              block_name: 'md',
              label: 'Acme account',
              fill: 'choice',
            },
            {
              kind: 'item',
              id: 'doc-removed',
              block_name: 'md',
              label: 'Old notes',
              fill: 'choice',
            },
          ],
        },
      })
    ).toEqual({
      description: 'Weekly renewals digest',
      variables: [
        {
          kind: 'item',
          id: 'channel-1',
          block_name: 'channel',
          label: 'customer-success',
          fill: 'shared',
        },
        {
          kind: 'item',
          id: 'doc-1',
          block_name: 'md',
          label: 'Acme account',
          fill: 'choice',
        },
        {
          kind: 'user',
          id: 'macro|priya@macro.com',
          label: 'Priya Shah',
          fill: 'shared',
        },
        {
          kind: 'user',
          id: 'macro|eric@macro.com',
          label: 'Eric',
          fill: 'activator',
        },
        {
          kind: 'time_zone',
          timezone: CRON.timezone,
          fill: 'activator',
        },
      ],
    });
  });
});
