/**
 * The flows area on fakes: a real store on the fake context's disk and log,
 * and an engine whose scripts are functions registered by their source text,
 * whose vault, browser and later tasks are recorded, not reached.
 */
import { createHash } from 'node:crypto';
import { fakeContext } from '../../../../testing/index.ts';
import type { HttpAnswer, HttpRequest } from '../../credentials/runtime.ts';
import type { FlowsPorts } from '../context.ts';
import {
  type EnginePorts,
  type JarCapture,
  type ParkItem,
  runFlowWith,
  type Session,
} from '../engine.ts';
import type { FlowDefinition } from '../model.ts';
import type { FlowArgs } from '../script.ts';
import { flowStore } from '../store.ts';

/** A fake page: where it is, which a script moves. */
export type FakePage = { url: string };

export type FakeMain = (args: FlowArgs<FakePage>) => Promise<unknown>;

export const definition = (
  over: Partial<FlowDefinition> = {}
): FlowDefinition => ({
  goal: 'List the open invoices',
  kind: 'api',
  inputs: {},
  credentials: {
    billing: {
      item: {
        teamId: 'team-1',
        itemId: 'item-1',
        name: 'Billing API key',
        kind: 'api',
      },
      field: 'secret',
    },
  },
  hosts: ['api.billing.example'],
  reauth: 'none',
  writes: false,
  ...over,
});

export const browserDefinition = (
  over: Partial<FlowDefinition> = {}
): FlowDefinition =>
  definition({
    goal: 'Read the ads review status',
    kind: 'browser',
    credentials: {},
    hosts: ['ads.example'],
    loginUrl: 'https://ads.example/login',
    reauth: 'browser-jar',
    ...over,
  });

export const rig = (start = '2026-12-10T10:00:00Z') => {
  const context = fakeContext({ start });
  const store = flowStore(context);
  /** Scripts by their source text: a "script" is any text registered here. */
  const scripts = new Map<string, FakeMain>();
  const sent: HttpRequest[] = [];
  const parked: ParkItem[] = [];
  const later: { label: string; task: string }[] = [];
  const captures: string[] = [];
  let ids = 0;
  const state: {
    unusable: string[];
    answer: (request: HttpRequest) => HttpAnswer;
    jar: boolean;
    capture: JarCapture;
    landing: string;
  } = {
    /** Names of credentials the vault won't let the agent use. */
    unusable: [],
    /** What the vault's host answers. */
    answer: (_request: HttpRequest): HttpAnswer => ({
      status: 200,
      headers: {},
      body: { invoices: 3 },
    }),
    /** Whether the flow has a fresh jar. */
    jar: false,
    /** What taking a jar from the browser gives. */
    capture: { kind: 'empty' },
    /** Where each new session's page starts. */
    landing: 'https://ads.example/status',
  };
  const engine: EnginePorts<FakePage> = {
    clock: context.clock,
    id: () => `run-${++ids}`,
    store,
    hash: (text) => createHash('sha256').update(text).digest('hex'),
    load: async (file) => {
      const source = await context.disk.read(file);
      const main = source === undefined ? undefined : scripts.get(source);
      if (main === undefined) throw new Error('the script exports no main');
      return { main };
    },
    unusable: async (credentials) =>
      Object.keys(credentials).filter((name) => state.unusable.includes(name)),
    request: async (input) => {
      sent.push(input);
      return state.answer(input);
    },
    session: async (_name, given): Promise<Session<FakePage> | undefined> => {
      if (!state.jar) return undefined;
      const page: FakePage = { url: state.landing };
      return {
        page,
        atLogin: async () =>
          given.loginUrl !== undefined && page.url.startsWith(given.loginUrl),
        close: async () => undefined,
      };
    },
    captureJar: async (name) => {
      captures.push(name);
      if (state.capture.kind === 'captured') state.jar = true;
      return state.capture;
    },
    park: async (item) => {
      parked.push(item);
      return `task-${parked.length}`;
    },
  };
  const flows: FlowsPorts = {
    store,
    clock: context.clock,
    id: () => `optimize-${++ids}`,
    hash: engine.hash,
    check: async ({ source }) =>
      source.includes('TYPE ERROR')
        ? "error TS2322: it doesn't fit"
        : undefined,
    run: (input) => runFlowWith(engine, input),
    captureJar: async (name) => {
      const index = await store.index(name);
      const version = index?.versions.find((v) => v.version === index.current);
      if (version === undefined) throw new Error(`no flow named ${name}`);
      return engine.captureJar(name, version.definition);
    },
    park: engine.park,
    later: async (task) => {
      later.push(task);
      return `task-later-${later.length}`;
    },
  };
  /** Registers a script under a source text of its own. */
  const script = (label: string, main: FakeMain): string => {
    const source = `export const main = async () => '${label}';\n`;
    scripts.set(source, main);
    return source;
  };
  const logText = async () =>
    (await context.disk.read(context.log.file('flows'))) ?? '';
  return {
    context,
    store,
    engine,
    flows,
    needs: { flows },
    state,
    sent,
    parked,
    later,
    captures,
    script,
    logText,
  };
};
