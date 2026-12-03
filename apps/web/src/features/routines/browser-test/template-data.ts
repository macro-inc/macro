import type { RoutineTemplate } from '@service-scheduled-action/generated/schemas';
import type {
  RoutineTemplateUpdate,
  VersionedRoutineTemplate,
} from '@service-scheduled-action/template-update';

/** The author: whoever shared the template. */
export const AUTHOR = 'macro|ana@example.com';
/** The viewer, who opens it from a message. */
export const VIEWER = {
  userId: 'macro|sam@example.com',
  email: 'sam@example.com',
  displayName: 'Sam Patel',
  timezone: 'America/New_York',
};

/** The author's private channel the trigger watches, and the viewer's own. */
export const PRIVATE_CHANNEL = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a01';
export const VIEWER_CHANNEL = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a02';
/** The author's private project a task property trigger watches, and the viewer's. */
export const PRIVATE_PROJECT = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a03';
export const VIEWER_PROJECT = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a04';
/** The author's own agent, which the viewer can't run, and one of the viewer's. */
export const PRIVATE_AGENT = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a05';
export const VIEWER_AGENT = '0192f0c4-7d1e-7a40-9c1e-2b9a6f3d1a06';
/** The system Project property. */
const PROJECT_PROPERTY = '00000001-0000-0000-0000-000000000014';

const mention = (kind: 'user' | 'document', data: object) =>
  `<m-${kind}-mention>${JSON.stringify(data)}</m-${kind}-mention>`;

const ANA = mention('user', {
  userId: AUTHOR,
  email: 'ana@example.com',
  displayName: 'Ana Ruiz',
});
const JORDAN = mention('user', {
  userId: 'macro|jordan@example.com',
  email: 'jordan@example.com',
  displayName: 'Jordan Lee',
});
const TRACKER = mention('document', {
  documentId: 'doc-tracker',
  documentName: 'Q4 launch tracker',
  blockName: 'md',
});
const CRIT = mention('document', {
  documentId: PRIVATE_CHANNEL,
  documentName: 'design-crit',
  blockName: 'channel',
});

const SOURCE = `export async function main(macro, knobs) {
  const since = Date.now() - knobs.days * 86_400_000;
  const messages = await macro.channels.messages(knobs.channel.id, { since });
  return { updates: messages.filter((m) => m.text.length >= knobs.minLength) };
}`;

/**
 * A shared routine with every kind of reference: a weekly schedule and a
 * trigger scoped to the author's private channel; a code step whose knobs
 * hold the author's channel, a private document, the author as the person to
 * tell, and plain values; and an Ask AI step whose instructions mention the
 * author, a teammate, a document the viewer can open and a channel they can't.
 */
export const TEMPLATE: RoutineTemplate = {
  id: 'routine-launch-digest',
  author: AUTHOR,
  name: 'Weekly launch digest',
  description:
    'Every Monday, gathers what changed in the launch channel and writes a short digest for the team.',
  active_count: 4,
  created_at: '2026-11-20T10:00:00Z',
  updated_at: '2026-11-28T16:30:00Z',
  appearance: { icon: { kind: 'macro', name: 'rocket' }, color: 'blue' },
  trigger: {
    type: 'multiple',
    triggers: [
      { type: 'cron', schedule: '0 0 9 * * 2', timezone: 'Europe/Madrid' },
      {
        type: 'events',
        filters: [
          { events: ['channel.mentioned'], ids: [PRIVATE_CHANNEL] },
          {
            events: ['task.property_changed'],
            property: {
              definitionId: PROJECT_PROPERTY,
              values: [PRIVATE_PROJECT],
            },
          },
        ],
      },
      // A launch-day kickoff the author set before sharing; past by now.
      { type: 'once', at: '2026-11-24T15:00:00Z' },
    ],
  },
  task: {
    steps: [
      {
        type: 'code',
        id: 'gather',
        title: 'Gather launch updates',
        summary: 'Reads the launch channel and the launch plan.',
        source: SOURCE,
        sentence:
          'Read the last {days} days of {channel} and {plan}, keep updates of at least {minLength} characters, and tell {person}.',
        knobs: [
          {
            type: 'number',
            name: 'days',
            label: 'Days to look back',
            value: 7,
            min: 1,
            max: 30,
          },
          {
            type: 'entity',
            name: 'channel',
            label: 'Launch channel',
            entity_types: ['channel'],
            value: { type: 'channel', id: 'channel-launch' },
          },
          {
            type: 'entity',
            name: 'plan',
            label: 'Launch plan',
            entity_types: ['document'],
            value: { type: 'document', id: 'document-plan' },
          },
          {
            type: 'number',
            name: 'minLength',
            label: 'Shortest update',
            value: 40,
          },
          {
            type: 'entity',
            name: 'person',
            label: 'Who to tell',
            entity_types: ['user'],
            value: { type: 'user', id: AUTHOR },
          },
          {
            type: 'text',
            name: 'heading',
            label: 'Digest heading',
            value: 'Launch week, Ana’s notes',
          },
          {
            type: 'choice',
            name: 'tone',
            label: 'Tone',
            value: 'Brief',
            options: ['Brief', 'Detailed', 'Bullet points'],
          },
        ],
      },
      {
        type: 'agent',
        agent: { bot_id: PRIVATE_AGENT },
        instructions: `Write a digest of the updates for ${ANA}. Call out anything blocked in ${TRACKER}, ask ${JORDAN} about open design questions, and post the digest in ${CRIT}.`,
      },
    ],
  },
  variables: [
    { kind: 'user', id: AUTHOR, label: 'Ana Ruiz', fill: 'activator' },
    {
      kind: 'item',
      id: 'doc-tracker',
      block_name: 'md',
      label: 'Q4 launch tracker',
      fill: 'shared',
    },
    {
      kind: 'user',
      id: 'macro|jordan@example.com',
      label: 'Jordan Lee',
      fill: 'shared',
    },
    {
      kind: 'item',
      id: PRIVATE_CHANNEL,
      block_name: 'channel',
      label: 'design-crit',
      fill: 'shared',
    },
    { kind: 'time_zone', timezone: 'Europe/Madrid', fill: 'activator' },
  ],
};

/**
 * The template's second version, after the viewer made a routine from the
 * first: its code reads a roadmap too (a new document knob, whose item the
 * viewer can't open) and no longer has a shortest update, and the Ask AI
 * step's instructions now also ask for risks.
 */
const SECOND_VERSION: VersionedRoutineTemplate = {
  ...TEMPLATE,
  version: 2,
  updated_at: '2026-12-02T09:00:00Z',
  description:
    'Every Monday, gathers what changed in the launch channel and on the roadmap and writes a short digest for the team.',
  task: {
    steps: [
      {
        type: 'code',
        id: 'gather',
        title: 'Gather launch and roadmap updates',
        summary: 'Reads the launch channel, the launch plan and the roadmap.',
        source: SOURCE.replace('knobs.minLength', '1'),
        sentence:
          'Read the last {days} days of {channel}, {plan} and {roadmap}, and tell {person}.',
        knobs: [
          ...('steps' in TEMPLATE.task
            ? (TEMPLATE.task.steps[0]?.type === 'code'
                ? (TEMPLATE.task.steps[0].knobs ?? [])
                : []
              ).filter((knob) => knob.name !== 'minLength')
            : []),
          {
            type: 'entity',
            name: 'roadmap',
            label: 'Roadmap',
            entity_types: ['document'],
            value: { type: 'document', id: 'document-roadmap' },
          },
        ],
      },
      {
        type: 'agent',
        agent: { bot_id: PRIVATE_AGENT },
        instructions: `Write a digest of the updates for ${ANA}, with a Risks section. Call out anything blocked in ${TRACKER}, ask ${JORDAN} about open design questions, and post the digest in ${CRIT}.`,
      },
    ],
  },
};

/** The update the viewer's routine is offered: version 2, after version 1. */
export const TEMPLATE_UPDATE: RoutineTemplateUpdate = {
  template: SECOND_VERSION,
  previous: { ...TEMPLATE, version: 1 },
  accepted_version: 1,
  ignored_version: null,
};

/** Which of the template's items the viewer can open. */
export const ACCESS = new Map([
  ['document-roadmap', false],
  ['doc-tracker', true],
  ['channel-launch', true],
  ['document-plan', false],
  [PRIVATE_CHANNEL, false],
  [PRIVATE_PROJECT, false],
]);
