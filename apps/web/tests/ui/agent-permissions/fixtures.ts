// Fixtures shaped like the gate contract: a hold on reading CRM contacts and
// their notes (design 20), a program blocked by a Deny, and the two
// ChangePermissions proposals of design 21.
import type {
  ChangePermissionsResult,
  MethodInfo,
  PermissionHold,
  ResolvedMethod,
  ShowPermissionsResult,
} from '../../../src/features/agent-permissions/core/model';

export const AGENT = 'Macro';
export const OWNER = 'Eric';
/** The title of the subagent run whose program waits (a child session). */
export const SUBAGENT = 'Audit the CRM contacts';

export const ASKED: MethodInfo[] = [
  {
    method: 'crm.search',
    entity: 'crm',
    entityLabel: 'CRM',
    kind: 'read',
    summary: 'Searches companies and people in the CRM.',
  },
  {
    method: 'Contact.profile',
    entity: 'contacts',
    entityLabel: 'Contact profiles',
    kind: 'read',
    summary: 'Reads a contact’s profile.',
  },
  {
    method: 'Contact.notes',
    entity: 'notes',
    entityLabel: 'Notes',
    kind: 'read',
    summary: 'Lists the notes on a contact.',
  },
];

export const SEND_EMAIL: MethodInfo = {
  method: 'emails.send',
  entity: 'email',
  entityLabel: 'Email',
  kind: 'send',
  summary: 'Send email.',
};

export const HOLD: PermissionHold = {
  executionId: '0b8f3c0e-8a0b-4c6e-9d2f-1a2b3c4d5e6f',
  sdk: [
    'export async function main({ macro, module }: CodeContext) {',
    '  const found = await macro.crm.search({ query: "Acme" });',
    '  const people = await Promise.all(',
    '    found.people.map((person) => macro.contacts.byId(person.id).profile())',
    '  );',
    '  const notes = await Promise.all(',
    '    found.people.map((person) => macro.contacts.byId(person.id).notes())',
    '  );',
    '  return { data: await module.summarize({ people, notes }) };',
    '}',
  ].join('\n'),
  module: [
    'export function summarize(input: { people: unknown[]; notes: unknown[] }) {',
    '  return { count: input.people.length, notes: input.notes.flat().length };',
    '}',
  ].join('\n'),
  methods: ASKED,
};

export const SEND_HOLD: PermissionHold = {
  executionId: '7c1d2e3f-4a5b-4c6d-8e9f-0a1b2c3d4e5f',
  sdk: [
    'export async function main({ macro }: CodeContext) {',
    '  await macro.emails.send({ to: ["ops@acme.example"], subject: "Follow-up", body: "…" });',
    '  return { data: null };',
    '}',
  ].join('\n'),
  methods: [SEND_EMAIL],
};

export const BLOCKED: ResolvedMethod[] = [
  {
    method: 'Task.delete',
    entity: 'tasks',
    entityLabel: 'Tasks',
    kind: 'delete',
    summary: 'Deletes a task.',
    state: 'deny',
    level: 'kind',
  },
  {
    method: 'channels.send',
    entity: 'channels',
    entityLabel: 'Channels',
    kind: 'send',
    summary: 'Posts a message in a channel.',
    state: 'deny',
    level: 'entity_kind',
  },
];

export const SHOW: ShowPermissionsResult = {
  agentId: 'bot-macro',
  policyId: 'policy-1',
  sessionId: 'session-1',
  reason: 'You asked what I may do with your tasks.',
  rows: [
    {
      target: { entity: 'tasks', kind: 'read' },
      state: 'allow',
      level: 'default',
    },
    {
      target: { entity: 'tasks', kind: 'write' },
      state: 'ask',
      level: 'entity_kind',
    },
    { target: { kind: 'send' }, state: 'ask', level: 'kind' },
    {
      target: { entity: 'tasks', kind: 'delete' },
      state: 'deny',
      level: 'kind',
    },
    {
      target: { method: 'Task.rename' },
      state: 'allow',
      level: 'session',
      methods: [
        {
          method: 'Task.rename',
          entity: 'tasks',
          entityLabel: 'Tasks',
          kind: 'write',
          summary: 'Rename the task.',
        },
      ],
    },
  ],
  message: 'Shown to the person.',
};

export const TASKS_PROPOSAL: ChangePermissionsResult = {
  agentId: 'bot-macro',
  policyId: 'policy-1',
  sessionId: 'session-1',
  reason: 'Make all my task permissions allowed.',
  applied: [],
  proposed: [
    {
      target: { entity: 'tasks', kind: 'write' },
      current: 'ask',
      proposed: 'allow',
      methodCount: 6,
    },
    {
      target: { entity: 'tasks', kind: 'delete' },
      current: 'deny',
      proposed: 'allow',
      methodCount: 2,
    },
  ],
  message: 'Proposed to the person.',
};

export const CHANNELS_PROPOSAL: ChangePermissionsResult = {
  agentId: 'bot-macro',
  policyId: 'policy-1',
  sessionId: 'session-1',
  reason: 'Always allow sending messages within Macro.',
  applied: [],
  proposed: [
    {
      target: { entity: 'channels', kind: 'send' },
      current: 'ask',
      proposed: 'allow',
      methodCount: 4,
    },
  ],
  message: 'Proposed to the person.',
};

/** One method's change, named in its row from the catalog. */
export const METHOD_PROPOSAL: ChangePermissionsResult = {
  agentId: 'bot-macro',
  policyId: 'policy-1',
  sessionId: 'session-1',
  reason: 'Propose changing task deletes to ask.',
  applied: [],
  proposed: [
    {
      target: { method: 'Task.delete' },
      current: 'deny',
      proposed: 'ask',
      methodCount: 1,
    },
  ],
  message: 'Proposed to the person.',
};

/** What the catalog says of the methods the fixtures name. */
export const METHOD_LABELS: Record<
  string,
  { entityLabel: string; kind: 'read' | 'write' | 'send' | 'delete' }
> = {
  'Task.delete': { entityLabel: 'Tasks', kind: 'delete' },
  'Task.rename': { entityLabel: 'Tasks', kind: 'write' },
};
