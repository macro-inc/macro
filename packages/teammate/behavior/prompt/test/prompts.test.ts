import 'temporal-polyfill/global';
import { expect, test } from 'bun:test';
import { aboutSection } from '../../capabilities/about/prompt.ts';
import { guardedDangers } from '../../capabilities/browser/danger.ts';
import { textInstructions } from '../../capabilities/browser/fast/text.ts';
import { weighPrompt } from '../../capabilities/calls/asks.ts';
import {
  firstMessage,
  systemAppend,
  uninvitedNote,
} from '../../capabilities/calls/brain.ts';
import { judgePrompt } from '../../capabilities/calls/judge.ts';
import { summaryPrompt } from '../../capabilities/calls/record.ts';
import {
  passedOnNote,
  replyPrompt,
  rescueTask,
} from '../../capabilities/chat/prompt.ts';
import { flowsModule } from '../../capabilities/flows/index.ts';
import { optimizeBrief, parkedTask } from '../../capabilities/flows/prompts.ts';
import {
  lateLine,
  lateRequest,
  stuckRequest,
  tickRequest,
} from '../../capabilities/heartbeat/prompt.ts';
import { starterPrinciples } from '../../capabilities/identity/principles.ts';
import {
  introduce,
  known,
  packagedHello,
  unknown,
} from '../../capabilities/identity/prompt.ts';
import { request } from '../../capabilities/later/index.ts';
import { arrivedWake } from '../../capabilities/mailbox/prompt.ts';
import { availablePrompt } from '../../capabilities/migrations/prompt.ts';
import {
  appraisePrompt,
  reflectPrompt,
} from '../../capabilities/people/appraise.ts';
import { section } from '../../capabilities/people/card.ts';
import { returnedWake } from '../../capabilities/screen/wake.ts';
import { decidedNote, decidedWake } from '../../capabilities/secrets/access.ts';
import {
  statusFacts,
  statusSystem,
} from '../../capabilities/status/compose.ts';
import { renderNotes } from '../../capabilities/steer/deliver.ts';
import {
  jobsSection,
  orphanedWork,
  steeredNote,
} from '../../capabilities/steer/index.ts';
import { diagnosisRequest } from '../../capabilities/telemetry/diagnosis.ts';
import { ourMessage } from '../../capabilities/telemetry/failures.ts';
import { settingsSection } from '../../context/settings.ts';
import owner from '../charter/owner.md' with { type: 'text' };
import { charter } from '../charter.ts';
import { currentTime } from '../current-time.ts';
import { fill } from '../fill.ts';

// Every prompt the agent and its side models are given, whole, for fixed
// inputs: a wording or order change shows up as a snapshot diff in review.

const message = {
  id: 'message-2',
  root: 'message-1',
  thread: 'message-1',
  dm: false,
  from: 'Owner',
  sender_id: 'macro|owner@example.com',
  at: '2026-11-30T12:00:00Z',
  text: 'Can you look at the launch doc?',
  channel_id: 'channel-1',
  channel: 'launch',
  mentioned: true,
  p: { addressed_to_me: 0.9 },
  traceparent: '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01',
};

const conversation = {
  channelId: 'channel-1',
  channel: 'launch',
  messages: [message],
};

const history = [
  {
    id: 'message-1',
    root: null,
    thread: null,
    dm: false,
    from: 'Teammate',
    sender_id: 'macro|teammate@example.com',
    at: '2026-11-30T11:58:00Z',
    text: 'The launch doc is up.',
  },
];

const said = [
  {
    id: 'message-2',
    sender_id: 'macro|owner@example.com',
    from: 'Owner',
    at: '2026-11-30T12:00:00Z',
    text: 'Thanks for fixing the build yesterday.',
  },
];

test('identity sections', () => {
  expect(unknown(undefined)).toMatchSnapshot('unknown, no name');
  expect(unknown('Ada')).toMatchSnapshot('unknown, named');
  expect(known('# Ada\n\nI keep the launch on track.')).toMatchSnapshot(
    'known'
  );
  expect(introduce(false, packagedHello)).toMatchSnapshot('introduce');
  expect(introduce(true, packagedHello)).toMatchSnapshot(
    'introduce, described'
  );
});

test('current time', () => {
  const now = Temporal.Instant.from('2026-12-03T17:04:00Z');
  expect(currentTime(now, undefined, true)).toMatchSnapshot('zone not known');
  expect(currentTime(now, 'America/New_York', true)).toMatchSnapshot(
    'zone known'
  );
  expect(currentTime(now, undefined, false)).toMatchSnapshot(
    'zone not known, side run'
  );
});

test('what you are', () => {
  expect(
    aboutSection({
      name: 'Ada',
      owner: 'Olive',
      team: 'Launch',
      computer: true,
      email: 'ada@example.net',
      voice: 'aura-2-orion-en',
      settings: {
        greetOnJoin: false,
        showTyping: true,
        reportUnansweredMail: true,
        typingKeyDelayMs: 30,
      },
      spend: { todayUsd: 1.5, last30DaysUsd: 42.25 },
    })
  ).toMatchSnapshot('everything known');
  expect(
    aboutSection({
      name: '',
      owner: undefined,
      team: undefined,
      computer: false,
      email: undefined,
      voice: undefined,
      settings: {
        greetOnJoin: true,
        showTyping: true,
        reportUnansweredMail: true,
        typingKeyDelayMs: 30,
      },
      spend: { todayUsd: undefined, last30DaysUsd: undefined },
    })
  ).toMatchSnapshot('nothing known');
});

test('wake requests', () => {
  expect(replyPrompt(conversation, history)).toMatchSnapshot('chat reply');
  expect(rescueTask(conversation, 'failed')).toMatchSnapshot('chat rescue');
  expect(
    tickRequest({ notes: 'state/memory/shared/notes.md', repository: true })
  ).toMatchSnapshot('heartbeat tick');
  expect(
    tickRequest({ notes: 'state/memory/shared/notes.md', repository: false })
  ).toMatchSnapshot('heartbeat tick, repository fine');
  const late = {
    due: '2026-11-09T11:40:00Z',
    now: Temporal.Instant.from('2026-11-09T15:00:00Z'),
  };
  expect(
    lateRequest({ request: 'Call the dentist back.', ...late })
  ).toMatchSnapshot('late scheduled wake');
  expect(lateLine({ text: 'The twilio thing.', ...late })).toMatchSnapshot(
    'late line to the owner'
  );
  expect(
    stuckRequest({ notes: 'state/memory/shared/notes.md' })
  ).toMatchSnapshot('heartbeat stuck check');
  expect(
    request(
      { task: 'Summarize the launch doc.', label: 'launch summary' },
      'later-1'
    )
  ).toMatchSnapshot('task, no report');
  expect(
    request(
      {
        task: 'Summarize the launch doc.',
        label: 'launch summary',
        channelId: 'channel-1',
        root: 'message-1',
      },
      'later-1'
    )
  ).toMatchSnapshot('task, report in thread');
  const resolved = [
    {
      pending: {
        teamId: 'team-1',
        itemId: 'item-1',
        name: 'Staging login',
        revision: 1,
      },
      outcome: 'usable' as const,
    },
    {
      pending: {
        teamId: 'team-1',
        itemId: 'item-2',
        name: 'Billing key',
        revision: 3,
      },
      outcome: 'denied' as const,
    },
  ];
  expect(decidedWake(resolved)).toMatchSnapshot('secrets decided, wake');
  expect(decidedNote(resolved)).toMatchSnapshot('secrets decided, note');
  const migration = {
    number: 2,
    title: 'config/screen.json: rename "size" to "resolution"',
    why: 'The runtime reads "resolution" from 0.3 on and ignores "size".',
    ownerMessage:
      'My runtime now calls my screen size "resolution".\nShall I rename the key? Nothing else changes.',
    touches: ['config/screen.json'],
    reversible: true,
    path: '/runtime/.migrations/02',
  };
  expect(
    availablePrompt({
      pending: [
        { ...migration, askOwner: true, askOwnerNow: true },
        {
          ...migration,
          number: 3,
          title: 'AGENT.md: reword "Calls"',
          path: '/runtime/.migrations/03',
          askOwner: true,
          askedOwnerAt: '2026-11-30T10:00:00Z',
          askOwnerNow: false,
        },
        {
          ...migration,
          number: 4,
          title: 'state: move the call log',
          reversible: false,
          path: '/runtime/.migrations/04',
          askOwner: false,
          askOwnerNow: false,
        },
      ],
    })
  ).toMatchSnapshot('migrations available');
  expect(
    diagnosisRequest({
      kind: 'script',
      name: 'RunCapabilityScript',
      version: 'own',
      step: 'threw',
      errorClass: 'threw',
      ourMessage: ourMessage('script', 'threw'),
      traceId: '4bf92f3577b34da6a3ce929d0e0e4736',
      at: '2026-12-01T14:03:22Z',
    })
  ).toMatchSnapshot('diagnosis of a failed script');
  expect(
    diagnosisRequest({
      kind: 'wake',
      name: 'schedules',
      version: '0.2.0',
      step: 'wake',
      errorClass: 'timed_out',
      ourMessage: ourMessage('wake', 'timed_out'),
      at: '2026-12-01T14:03:22Z',
    })
  ).toMatchSnapshot('diagnosis of a failure with no trace');
});

test('a hand-back', () => {
  const base = {
    kind: 'controlReturned' as const,
    driveId: 'd1',
    at: '2026-12-01T12:05:00Z',
  };
  expect(
    returnedWake(
      {
        ...base,
        driver: { name: 'Alex Rivera' },
        note: 'Signed you in to the bank.',
      },
      { refused: true, asked: false }
    )
  ).toMatchSnapshot('screen returned, wake');
  expect(
    returnedWake(
      { ...base, driver: { name: null } },
      { refused: true, asked: false }
    )
  ).toMatchSnapshot('screen returned without a name or note, wake');
  expect(
    returnedWake(
      { ...base, driver: { name: 'Alex Rivera' }, note: 'Done.' },
      { refused: false, asked: true }
    )
  ).toMatchSnapshot('screen returned after the agent asked for it');
  expect(
    returnedWake(
      { ...base, driver: { name: 'Alex Rivera' } },
      { refused: false, asked: false }
    )
  ).toMatchSnapshot('screen returned with nothing of the agent waiting');
});

test('mail arrived', () => {
  expect(
    arrivedWake({ messageId: 'mail-1', injectionRisk: 'medium' })
  ).toMatchSnapshot('mail arrived, wake');
  expect(
    arrivedWake({
      messageId: 'mail-2',
      injectionRisk: 'low',
      expected: { fromDomain: 'vendor.example' },
    })
  ).toMatchSnapshot('mail arrived, expected by a sign-up');
});

test('people card', () => {
  expect(
    section(
      [{ id: 'macro|owner@example.com', name: 'Owner', scope: 'shared' }],
      new Map(),
      Temporal.Instant.from('2026-11-30T12:00:00Z'),
      {
        me: 'macro|agent@example.com',
        owner: 'macro|owner@example.com',
        name: 'Ada',
      }
    )
  ).toMatchSnapshot('owner, no record');
});

test('call brain', () => {
  const persona = { name: 'Ada', owner: 'macro|owner@example.com' };
  expect(systemAppend(persona, undefined, undefined)).toMatchSnapshot(
    'system, nothing known'
  );
  expect(
    systemAppend(
      persona,
      '# Ada\n\nI keep the launch on track.',
      '# Your charter\n\nCharter text.'
    )
  ).toMatchSnapshot('system, identity and charter');
  expect(
    firstMessage({
      briefing: 'Briefing.',
      callId: 'call-1',
      channel: 'channel-1',
    })
  ).toMatchSnapshot('first message');
  expect(
    firstMessage({
      briefing: 'Briefing.',
      callId: 'call-1',
      placed: { target: 'Owner', asker: 'Teammate', opening: 'Hi, it is Ada.' },
      note: uninvitedNote('the call is about the launch'),
    })
  ).toMatchSnapshot('first message, placed');
});

test('side models', () => {
  expect(statusSystem).toMatchSnapshot('status line, system');
  expect(
    statusFacts(
      {
        job: 'Sign up for the conference',
        wakes: [
          {
            id: 'wake-1',
            event: 'conversations',
            request: 'Reply to the launch thread.',
            messages: ['Can you sign me up for the conference?'],
            startedAt: Temporal.Instant.from('2026-11-30T12:00:00Z'),
            capabilities: ['solveCaptcha'],
            desktop: 'left_click',
            captcha: { host: 'conference.example' },
          },
        ],
      },
      []
    )
  ).toMatchSnapshot('status line, facts');
  expect(
    summaryPrompt('Timmy', [
      { name: 'Tod', text: 'I will post the password after the call.' },
      { name: 'Timmy', text: 'Thanks. I will rotate it Friday.' },
    ])
  ).toMatchSnapshot('call summary');
  expect(
    judgePrompt(
      {
        kind: 'channel',
        title: 'Launch sync',
        channel: 'launch',
        createdBy: 'macro|owner@example.com',
        attendees: ['macro|owner@example.com'],
        messages: [
          {
            id: 'message-1',
            from: 'Owner',
            at: '2026-11-30T11:58:00Z',
            text: 'Sync on the launch?',
          },
        ],
      },
      { about: 'I keep the launch on track.', work: 'None.' }
    )
  ).toMatchSnapshot('join a call');
  expect(
    weighPrompt({
      name: 'Teammate',
      words: 'Can you help me with the release notes?',
      topic: 'Launch checklist.',
      current: 'With Owner, who called you.',
    })
  ).toMatchSnapshot('switch calls');
  expect(appraisePrompt(said, [], 'Ada')).toMatchSnapshot('appraise');
  expect(
    reflectPrompt(
      {
        id: 'macro|owner@example.com',
        name: 'Owner',
        events: [
          {
            at: '2026-11-29T12:00:00Z',
            act: 'helped',
            importance: 2,
            note: 'Fixed my build.',
            private: false,
            source: 'message-2',
          },
        ],
        details: [],
      },
      'Ada'
    )
  ).toMatchSnapshot('reflect');
  expect(textInstructions).toMatchSnapshot('browser field text');
});

/** A new teammate's `AGENT.md`: no standing instructions yet. */
const standing = '## Standing instructions\n\nNone yet.\n';

test('notes for a running wake', () => {
  expect(
    renderNotes([
      {
        id: 'note-1',
        kind: 'message',
        at: '2026-11-30T12:00:00Z',
        text: 'A message about this task: use the work email.',
      },
      {
        id: 'note-2',
        kind: 'computer',
        at: '2026-11-30T12:01:00Z',
        text: 'Your owner drove your screen.',
      },
    ])
  ).toMatchSnapshot('notes');
  expect(steeredNote('Owner: "use the work email instead"')).toMatchSnapshot(
    'passed on'
  );
  expect(
    jobsSection([
      {
        wakeId: 'wake-1',
        event: 'schedules',
        startedAt: '2026-11-30T12:00:00Z',
        job: { taskId: 'later-1', label: 'sign up for Slack' },
      },
    ])
  ).toMatchSnapshot('tasks running now');
  expect(settingsSection(['mcpCallsPerWake', 'nmae'])).toMatchSnapshot(
    'agent.json keys the runtime ignores'
  );
  expect(
    orphanedWork({ taskId: 'later-1', label: 'sign up for Slack' }, [
      {
        id: 'note-1',
        kind: 'message',
        at: '2026-11-30T12:00:00Z',
        text: steeredNote('Owner: "use the work email instead"'),
      },
    ])
  ).toMatchSnapshot('messages its run never read');
  expect(passedOnNote(message)).toMatchSnapshot('posted in the task thread');
});

test('charter', () => {
  const principles = starterPrinciples(undefined);
  expect(charter({ principles, standing })).toMatchSnapshot('new teammate');
  expect(charter({ principles, standing: '' })).toBe(
    charter({ principles, standing: '\n' })
  );
  expect(
    charter({
      principles: '- I write {{that}} as is.',
      standing:
        '## Standing instructions\n\n- 2026-11-30: write {{this}} as is.\n',
    })
  ).toContain('{{this}}');
});

test("the owner's approvals are one list, one bullet per guarded danger", () => {
  const named = [...owner.matchAll(/\(`([a-z_]+)`\)[;.]\n/g)].map(
    ([, danger]) => danger
  );
  expect(named).toEqual([...guardedDangers]);
});

test('the charter is the base, then the principles, then the standing instructions', () => {
  const text = charter({
    principles: 'MY-PRINCIPLES-TEXT',
    standing: 'MY-STANDING-TEXT',
  });
  const wins = text.indexOf('Hard safety boundaries');
  expect(wins).toBeGreaterThan(0);
  expect(text).toContain('Operational defaults');
  expect(text.indexOf('MY-PRINCIPLES-TEXT')).toBeGreaterThan(wins);
  expect(text.indexOf('MY-STANDING-TEXT')).toBeGreaterThan(
    text.indexOf('MY-PRINCIPLES-TEXT')
  );
  expect(text.endsWith('MY-STANDING-TEXT')).toBe(true);
});

test('flows: an optimize pass, a parked flow, and the module docs', () => {
  expect(
    optimizeBrief({
      name: 'open-invoices',
      goal: 'List the open invoices',
      records: '/agent/state/private/flows/open-invoices',
      current: 'version 2',
      optimizeId: 'optimize-1',
    })
  ).toMatchSnapshot('optimize');
  for (const reason of ['human-sign-in', 'repairs-failed'] as const)
    expect(
      parkedTask({
        flow: 'open-invoices',
        goal: 'List the open invoices',
        version: 2,
        reason,
      })
    ).toMatchSnapshot(`parked: ${reason}`);
  expect(flowsModule.docs).toMatchSnapshot('docs');
});

test('fill', () => {
  expect(fill('Hi {{name}}, {{name}}.\n', { name: '{{other}}' })).toBe(
    'Hi {{other}}, {{other}}.'
  );
  expect(() => fill('Hi {{name}}.')).toThrow('no value for {{name}}');
  expect(() => fill('Hi.', { name: 'Ada' })).toThrow('no place for name');
});
