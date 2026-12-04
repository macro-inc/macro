import { describe, expect, test } from 'bun:test';
import { z } from 'zod';
import { type Skills, showSkills } from '../index.ts';
import type { Listed } from '../library.ts';
import {
  chosen,
  mostQuestions,
  questionBatches,
  type RoutePorts,
  route,
  routeAttributes,
  routeDeadlineMs,
  suggestion,
} from '../routing.ts';
import { skill } from '../skill.ts';

const make = (name: string): Listed => ({
  source: 'macro',
  skill: skill({
    name,
    version: 1,
    useWhen: `Use when you must ${name.replace('-', ' ')}.`,
    input: z.object({ site: z.url(), plan: z.string().optional() }),
    output: z.object({ account: z.string() }),
    needs: {},
    run: async () => ({ account: 'a' }),
  }),
});

const logIn = make('log-in');
const signUp = make('sign-up');
const readCode = make('read-code');
const wake = {
  event: 'chat',
  request: 'Sign in to Linear and check the board',
};

/** A sleep that never ends: the deadline never comes. */
const never = (): Promise<void> => new Promise(() => undefined);

describe('routing', () => {
  test('asks one question per skill, at most 32 to a request, keyed by full name', () => {
    const many = Array.from({ length: 40 }, (_, index) =>
      make(`skill-${index}`)
    );
    const batches = questionBatches(many);
    expect(batches.map((batch) => Object.keys(batch).length)).toEqual([
      mostQuestions,
      8,
    ]);
    expect(questionBatches([logIn])[0]).toEqual({
      'macro/log-in':
        'Would this skill help do what the request asks? Use when you must log in.',
    });
  });

  test('chooses at most two skills it is sure of, surest first', () => {
    expect(
      chosen([logIn, signUp, readCode], {
        'macro/log-in': 0.95,
        'macro/sign-up': 0.81,
        'macro/read-code': 0.85,
      }).map((listed) => listed.skill.name)
    ).toEqual(['log-in', 'read-code']);
    expect(chosen([logIn], { 'macro/log-in': 0.79 })).toEqual([]);
  });

  test("a routing's span names the chosen skills and the surest answers, never the request", () => {
    expect(
      routeAttributes(
        {
          kind: 'chosen',
          skills: [logIn],
          scores: [
            { name: 'macro/log-in', probability: 0.93 },
            { name: 'macro/sign-up', probability: 0.41 },
          ],
        },
        3
      )
    ).toEqual({
      'skill.route.outcome': 'chosen',
      'skill.route.candidates': 3,
      'skill.route.chosen': 1,
      'skill.route.chosen_names': 'macro/log-in',
      'skill.route.top': 'macro/log-in',
      'skill.route.top_p': 0.93,
      'skill.route.scores': 'macro/log-in=0.93,macro/sign-up=0.41',
    });
    expect(routeAttributes({ kind: 'timeout' }, 3)).toEqual({
      'skill.route.outcome': 'timeout',
      'skill.route.candidates': 3,
    });
  });

  test('routes the request to the skills that are on', async () => {
    const asked: unknown[] = [];
    const ports: RoutePorts = {
      decide: async (input, questions) => {
        asked.push(input);
        return Object.fromEntries(
          Object.keys(questions).map((key) => [
            key,
            key === 'macro/log-in' ? 0.9 : 0.1,
          ])
        );
      },
      sleep: never,
    };
    const off = { ...signUp, off: 'turned off' };
    const routed = await route([logIn, off], ports, wake);
    expect(routed).toEqual({
      kind: 'chosen',
      skills: [logIn],
      scores: [{ name: 'macro/log-in', probability: 0.9 }],
    });
    expect(asked).toEqual([{ wake: 'chat', request: wake.request }]);
  });

  test('gives up at the deadline, and says when the service failed', async () => {
    let waited = 0;
    const slow: RoutePorts = {
      decide: () => new Promise(() => undefined),
      sleep: async (ms) => {
        waited = ms;
      },
    };
    expect(await route([logIn], slow, wake)).toEqual({ kind: 'timeout' });
    expect(waited).toBe(routeDeadlineMs);
    const down: RoutePorts = {
      decide: async () => {
        throw new Error('503');
      },
      sleep: never,
    };
    expect(await route([logIn], down, wake)).toEqual({
      kind: 'failed',
      error: '503',
    });
  });

  test('adds a short contract per suggested skill to the wake, and nothing when none fits', async () => {
    const skills = (suggested: readonly Listed[]): Skills => ({
      all: () => [],
      guides: () => [],
      list: async () => [],
      suggest: async () => suggested,
      run: async () => {
        throw new Error('not here');
      },
    });
    const added: string[] = [];
    const hook = {
      wake: { event: { name: 'chat', payload: {} }, request: wake.request },
      add: (text: string) => added.push(text),
    };
    await showSkills(hook, { skills: skills([]) });
    expect(added).toEqual([]);
    await showSkills(hook, { skills: skills([logIn]) });
    expect(added).toEqual([suggestion([logIn])]);
    expect(suggestion([logIn])).toContain(
      '- macro/log-in: Use when you must log in. { site, plan? } → { account }'
    );
  });
});
