import { expect, test } from 'bun:test';
import { weighPrompt } from '../../capabilities/calls/asks.ts';
import {
  firstMessage,
  systemAppend,
  uninvitedNote,
} from '../../capabilities/calls/brain.ts';
import { judgePrompt } from '../../capabilities/calls/judge.ts';
import { openCodeConfig } from '../../capabilities/captcha/opencode.ts';
import {
  passedOnNote,
  replyPrompt,
  rescueTask,
} from '../../capabilities/chat/prompt.ts';
import { renderEvent } from '../../capabilities/computer/events.ts';
import { tickRequest } from '../../capabilities/heartbeat/prompt.ts';
import {
  introduce,
  known,
  unknown,
} from '../../capabilities/identity/prompt.ts';
import { request } from '../../capabilities/later/index.ts';
import {
  appraisePrompt,
  reflectPrompt,
} from '../../capabilities/people/appraise.ts';
import { section } from '../../capabilities/people/card.ts';
import { decidedNote, decidedWake } from '../../capabilities/secrets/access.ts';
import { renderNotes } from '../../capabilities/steer/deliver.ts';
import {
  jobsSection,
  orphanedWork,
  steeredNote,
} from '../../capabilities/steer/index.ts';
import { handedBackRequest } from '../../events/handlers/computer.ts';
import { charter } from '../charter.ts';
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
  expect(introduce).toMatchSnapshot('introduce');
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
  expect(
    openCodeConfig({
      relay: { url: 'http://127.0.0.1:1', token: 'token' },
      browser: 'http://127.0.0.1:2',
      runId: 'run-1',
      server: 'mcp.ts',
      record: 'record.jsonl',
      screenDriver: 'driver',
      bun: 'bun',
      telemetry: { agentId: 'agent-1', environment: {} },
    }).agent
  ).toMatchSnapshot('captcha solver');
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

test('computer events', () => {
  const handBack = {
    name: 'computer.screen.handBack' as const,
    driverName: 'Owner',
    startedAt: '2026-11-30T12:00:00Z',
    endedAt: '2026-11-30T12:03:00Z',
    note: 'I cleared the check: carry on.',
    reason: 'handBack' as const,
  };
  expect(
    [
      renderEvent({
        name: 'computer.screen.takeOver',
        driverName: 'Owner',
        startedAt: '2026-11-30T12:00:00Z',
      }),
      renderEvent(handBack),
      renderEvent({ ...handBack, note: null, reason: 'lapsed' }),
      renderEvent({
        name: 'computer.solver.started',
        solveId: 's1',
        at: '2026-11-30T12:00:00Z',
      }),
      renderEvent({
        ...handBack,
        driverName: null,
        note: null,
        reason: 'idle',
      }),
      renderEvent({
        ...handBack,
        note: null,
        reason: 'disconnected',
      }),
      renderEvent({
        name: 'computer.browser.dialog',
        type: 'confirm',
        message: 'Leave this page?',
      }),
      renderEvent({
        name: 'computer.browser.tab',
        change: 'opened',
        url: 'https://example.com/signup',
      }),
      renderEvent({
        name: 'computer.browser.download',
        change: 'saved',
        file: 'invoice.pdf',
        path: '/home/agent/Downloads/invoice.pdf',
      }),
      renderEvent({
        name: 'computer.solver.ended',
        solveId: 's1',
        at: '2026-11-30T12:01:00Z',
        outcome: 'solved',
      }),
    ].join('\n\n')
  ).toMatchSnapshot('notes');
  expect(handedBackRequest(handBack)).toMatchSnapshot('hand-back wake');
});

test('charter', () => {
  expect(charter(standing)).toMatchSnapshot('new teammate');
  expect(charter('')).toBe(charter('\n'));
  expect(
    charter('## Standing instructions\n\n- 2026-11-30: write {{this}} as is.\n')
  ).toContain('{{this}}');
});

test('fill', () => {
  expect(fill('Hi {{name}}, {{name}}.\n', { name: '{{other}}' })).toBe(
    'Hi {{other}}, {{other}}.'
  );
  expect(() => fill('Hi {{name}}.')).toThrow('no value for {{name}}');
  expect(() => fill('Hi.', { name: 'Ada' })).toThrow('no place for name');
});
