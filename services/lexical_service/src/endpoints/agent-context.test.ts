import '../polyfills/prism';
import { describe, expect, it } from 'bun:test';
import { fromHono } from 'chanfana';
import { Hono } from 'hono';
import { AgentContextEndpoint } from './agent-context';

const app = new Hono();
fromHono(app).post('/agent-context', AgentContextEndpoint);
const request = (body: unknown) =>
  app.request('/agent-context', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

describe('agent context', () => {
  it.each([
    'channel',
    'document',
    'initiative',
    'crm_company',
    'crm_contact',
    'call',
  ])('composes a prompt posted on a %s parent', async (type) => {
    const response = await request({
      promptMarkdown: 'tell me more',
      parent: { type, id: 'parent-1' },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`conversation type=\\"${type}\\"`);
  });

  it('composes a turn of a private conversation', async () => {
    const response = await request({
      promptMarkdown: 'what changed?',
      trigger: {
        kind: 'conversation',
        surface: {
          type: 'channel',
          id: 'dm-1',
          channel_type: 'direct_message',
        },
        prompt_message_id: 'm-1',
        sender: { id: 'macro|ada@example.com', name: 'Ada' },
        reply_target: { kind: 'none' },
      },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`trigger kind=\\"conversation\\"`);
    expect(markdown).toContain('your private conversation with the user');
  });

  it('composes a run of a routine that fires once', async () => {
    const response = await request({
      promptMarkdown: 'Check whether the deploy finished.',
      trigger: {
        kind: 'routine',
        routine_id: 'r-1',
        name: 'Check back on the deploy',
        owner: { id: 'macro|ada@example.com', name: 'Ada' },
        instructions: 'Report the deploy status in the thread.',
        triggers: [{ type: 'once', at: '2026-10-08T09:00:02Z' }],
        firing: {
          type: 'scheduled',
          scheduled_for: '2026-10-08T09:00:02Z',
          schedule: 'once at 2026-10-08T09:00:02+00:00',
        },
      },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`once at=\\"2026-10-08T09:00:02Z\\"`);
  });

  it('keeps the start date of a task whose start date arrived', async () => {
    const response = await request({
      promptMarkdown: 'Tell the team the work has started.',
      trigger: {
        kind: 'routine',
        routine_id: 'r-1',
        name: 'Kick off',
        owner: { id: 'macro|ada@example.com', name: 'Ada' },
        instructions: 'Post in the channel when the task starts.',
        triggers: [{ type: 'events', events: ['task.starting'] }],
        firing: {
          type: 'event',
          event: {
            event: 'task_starting',
            task: {
              id: 'task-1',
              title: 'Draft the plan',
              markdown: '',
              start: '2026-12-07T09:00:00Z',
            },
          },
        },
      },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`arrived date=\\"start\\"`);
    expect(markdown).toContain(`start=\\"2026-12-07T09:00:00Z\\"`);
  });

  it('names the agent and the confidence of an inferred follow-up', async () => {
    const response = await request({
      promptMarkdown: 'pickle, can you take this?',
      agent: { id: 'bot|b-1', name: 'pickle', handle: 'pickle' },
      trigger: {
        kind: 'follow_up',
        addressed_by: 'inferred',
        confidence: 72,
        discussion: {
          surface: { type: 'channel', id: 'c-1', channel_type: 'public' },
          prompt_message_id: 'm-1',
          sender: { id: 'macro|ada@example.com', name: 'Ada' },
          reply_target: { kind: 'none' },
        },
      },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`you name=\\"pickle\\"`);
    expect(markdown).toContain(`confidence=\\"72\\"`);
  });

  it('states the current time the harness sends', async () => {
    const response = await request({
      promptMarkdown: 'what is due today?',
      currentTime: {
        iso: '2026-09-24T16:03:36-04:00',
        local: 'Thursday, September 24, 2026, 4:03 PM',
        timeZone: 'America/New_York',
      },
    });
    expect(response.status).toBe(200);
    const { markdown }: { markdown: string } = await response.json();
    expect(markdown).toContain(`time_zone=\\"America/New_York\\"`);
    expect(markdown).toContain('Thursday, September 24, 2026, 4:03 PM');
  });
});
