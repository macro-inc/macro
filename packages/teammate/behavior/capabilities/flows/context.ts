/**
 * The flows area's context: the store on the agent's disk, and the engine's
 * real ports. A flow runs in the agent's own process, where its vault items
 * are used and its cookie jar is decrypted; a script's process sends
 * `runFlow` and `captureCookieJar` there over the relay (`bridge.ts`). The
 * only file of the area that touches the world.
 */
import { createHash } from 'node:crypto';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { type Checker, checker } from '@macro-inc/muppet/utilities/scripts';
import type { Clock } from '@macro-inc/muppet/utilities/time';
import { type Page, chromium as playwright } from 'playwright-core';
import typescript from 'typescript';
import { z } from 'zod';
import { readJson, writeJson } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import { macroKey } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import type { Work } from '../../contracts.ts';
import type { BrowserPorts } from '../browser/context.ts';
import { credentialsPorts } from '../credentials/context.ts';
import { type Needs as SecretsNeeds, searchSecrets } from '../secrets/index.ts';
import { flowsClient, flowsHandler } from './bridge.ts';
import { routeName } from './config.ts';
import {
  type EnginePorts,
  type JarCapture,
  type ParkItem,
  type RunInput,
  type RunResult,
  runFlowWith,
} from './engine.ts';
import {
  atLoginUrl,
  type Jar,
  JarCookieSchema,
  JarSchema,
  jarFresh,
  jarOf,
} from './jar.ts';
import type { FlowDefinition, FlowKind } from './model.ts';
import { currentVersion } from './model.ts';
import { parkedTask } from './prompts.ts';
import { scriptTypes } from './script.ts';
import { type FlowStore, flowStore } from './store.ts';

/** What a script's check is given. */
export type CheckRequest = {
  readonly name: string;
  readonly version: number;
  readonly kind: FlowKind;
  readonly source: string;
};

/** What the flows functions use, wherever they run. */
export type FlowsPorts = {
  readonly store: FlowStore;
  readonly clock: Pick<Clock, 'now'>;
  readonly id: () => string;
  readonly hash: (text: string) => string;
  /** The script's type errors against what its kind must export, or none. */
  readonly check: (request: CheckRequest) => Promise<string | undefined>;
  /** Runs a flow: in the agent's process, or over the relay to it. */
  readonly run: (input: RunInput) => Promise<RunResult>;
  readonly captureJar: (name: string) => Promise<JarCapture>;
  /** Parks a flow as a later task of your own that messages nobody. */
  readonly park: (item: ParkItem) => Promise<string | undefined>;
  /** Hands a task to a later run of your own (an optimize pass); its id. */
  readonly later: (task: {
    readonly label: string;
    readonly task: string;
  }) => Promise<string>;
};

/** What the area is given by the others. */
export type FlowsDeps = {
  readonly secrets: SecretsNeeds;
  readonly work: Pick<Work, 'start'>;
  readonly browser: Pick<BrowserPorts, 'config' | 'busy'>;
};

/** An encrypted jar on disk: AES-GCM under a key only the agent's process can make. */
const Sealed = z.object({ iv: z.string(), data: z.string() });

const base64 = (bytes: Uint8Array): string =>
  Buffer.from(bytes).toString('base64');
const bytesOf = (text: string): Uint8Array<ArrayBuffer> =>
  new Uint8Array(Buffer.from(text, 'base64'));

/** Salt for the jar key: its purpose, so the key is good for nothing else. */
const jarKeySalt = 'macro-teammate-flow-cookie-jar';

/**
 * The key a flow's jar is sealed with: derived from the agent's Macro key
 * (HKDF), so a script's process, which has no credential, can't open it,
 * and a rotated key just makes the jar unreadable, which signs in again.
 */
const jarKey = async (base: Base, name: string): Promise<CryptoKey> => {
  const encoder = new TextEncoder();
  const material = await crypto.subtle.importKey(
    'raw',
    encoder.encode(await base.credentials.get(macroKey)),
    'HKDF',
    false,
    ['deriveKey']
  );
  return crypto.subtle.deriveKey(
    {
      name: 'HKDF',
      hash: 'SHA-256',
      salt: encoder.encode(jarKeySalt),
      info: encoder.encode(name),
    },
    material,
    { name: 'AES-GCM', length: 256 },
    false,
    ['encrypt', 'decrypt']
  );
};

const sealJar = async (base: Base, name: string, jar: Jar) => {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = await crypto.subtle.encrypt(
    { name: 'AES-GCM', iv },
    await jarKey(base, name),
    new TextEncoder().encode(JSON.stringify(jar))
  );
  return { iv: base64(iv), data: base64(new Uint8Array(data)) };
};

const openJar = async (
  base: Base,
  name: string,
  file: string
): Promise<Jar | undefined> => {
  const sealed = await readJson(base.disk, file, Sealed);
  if (sealed === undefined) return undefined;
  try {
    const plain = await crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: bytesOf(sealed.iv) },
      await jarKey(base, name),
      bytesOf(sealed.data)
    );
    const parsed = JarSchema.safeParse(
      JSON.parse(new TextDecoder().decode(plain))
    );
    return parsed.success ? parsed.data : undefined;
  } catch {
    // Sealed under another key, or damaged: as good as none.
    return undefined;
  }
};

/** The type check of a version's script, by its kind's module type, with one checker per process. */
const scriptChecker = (base: Base) => {
  let made: Checker | undefined;
  return async (
    store: FlowStore,
    { name, version, kind, source }: CheckRequest
  ): Promise<string | undefined> => {
    made ??= checker({ typescript, config: base.config.tsconfig });
    const paths = store.paths(name);
    const file = paths.script(version);
    const holder = `${file}.check.ts`;
    const type = kind === 'api' ? 'ApiFlowModule' : 'BrowserFlowModule';
    return made.check({
      [file]: source,
      [holder]: `import type { ${type} } from ${JSON.stringify(scriptTypes)};\nimport * as flow from ${JSON.stringify(file)};\nexport const checked: ${type} = flow;\n`,
    });
  };
};

/** The engine's real ports, in the agent's own process. */
const enginePorts = (
  base: Base,
  store: FlowStore,
  deps: FlowsDeps,
  park: (item: ParkItem) => Promise<string | undefined>
): EnginePorts<Page> => {
  const { vaultCredentials } = credentialsPorts(base);
  const urlsOf = (definition: FlowDefinition) =>
    definition.hosts.map((host) => `https://${host}/`);
  return {
    clock: base.clock,
    id: () => Bun.randomUUIDv7(),
    store,
    hash: (text) => createHash('sha256').update(text).digest('hex'),
    load: async (file) => {
      const module: unknown = await import(file);
      if (
        typeof module !== 'object' ||
        module === null ||
        !('main' in module) ||
        typeof module.main !== 'function'
      )
        throw new Error('the script exports no main');
      const { main } = module;
      return {
        main: async (args) => {
          const output: unknown = await main(args);
          return output;
        },
      };
    },
    unusable: async (credentials) => {
      const named = Object.entries(credentials);
      if (named.length === 0) return [];
      const missing: string[] = [];
      for (const [name, credential] of named) {
        const hits = await searchSecrets(deps.secrets, {
          query: credential.item.name,
        }).catch(() => []);
        const hit = hits.find(
          ({ itemId }) => itemId === credential.item.itemId
        );
        if (hit?.access !== 'usable') missing.push(name);
      }
      return missing;
    },
    request: (input) => vaultCredentials.request(input),
    session: async (name, definition) => {
      const jar = await openJar(base, name, store.paths(name).jar);
      if (jar === undefined || !jarFresh(jar, base.clock.now()))
        return undefined;
      // A context of its own on your browser: its cookies are the jar's,
      // never your profile's, and it goes when the run ends.
      const browser = await playwright.connectOverCDP(
        deps.browser.config.endpoint
      );
      try {
        const context = await browser.newContext({
          storageState: { cookies: [...jar.cookies], origins: [] },
        });
        const page = await context.newPage();
        const { loginUrl } = definition;
        return {
          page,
          atLogin: async () =>
            loginUrl !== undefined && atLoginUrl(page.url(), loginUrl),
          close: async () => {
            await context.close().catch(() => undefined);
            await browser.close();
          },
        };
      } catch (error) {
        await browser.close().catch(() => undefined);
        throw error;
      }
    },
    captureJar: (name, definition) =>
      deps.browser.busy.hold(async () => {
        const browser = await playwright.connectOverCDP(
          deps.browser.config.endpoint
        );
        try {
          const profile = browser.contexts()[0];
          const cookies =
            profile === undefined
              ? []
              : await profile.cookies(urlsOf(definition));
          const jar = jarOf(
            cookies.flatMap((cookie) => {
              const parsed = JarCookieSchema.safeParse(cookie);
              return parsed.success ? [parsed.data] : [];
            }),
            definition.hosts
          );
          if (jar.cookies.length === 0) return { kind: 'empty' as const };
          await writeJson(
            base.disk,
            store.paths(name).jar,
            await sealJar(base, name, jar)
          );
          return {
            kind: 'captured' as const,
            cookies: jar.cookies.length,
            ...(jar.expiresAt === undefined
              ? {}
              : { expiresAt: jar.expiresAt }),
          };
        } finally {
          // Disconnects; your browser keeps running.
          await browser.close();
        }
      }),
    park,
  };
};

const made = new WeakMap<Base, FlowsPorts>();

const makePorts = (base: Base, deps: FlowsDeps): FlowsPorts => {
  const store = flowStore(base);
  const check = scriptChecker(base);
  const park = async (item: ParkItem): Promise<string | undefined> =>
    (
      await deps.work.start({
        label: `Parked: the ${item.flow} flow`,
        task: parkedTask(item),
        priority: 'low',
        computer: true,
        internal: true,
      })
    ).id;
  const shared = {
    store,
    clock: base.clock,
    id: () => Bun.randomUUIDv7(),
    hash: (text: string) => createHash('sha256').update(text).digest('hex'),
    check: (request: CheckRequest) => check(store, request),
    park,
    later: async (task: { readonly label: string; readonly task: string }) =>
      (
        await deps.work.start({
          ...task,
          priority: 'low',
          computer: true,
          internal: true,
        })
      ).id,
  };
  if (base.side.kind === 'script') {
    const client = flowsClient({
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
      trace: base.trace,
    });
    return { ...shared, run: client.run, captureJar: client.captureJar };
  }
  const engine = enginePorts(base, store, deps, park);
  const captureJar = async (name: string): Promise<JarCapture> => {
    const index = await store.index(name);
    const version = index === undefined ? undefined : currentVersion(index);
    if (version === undefined) throw new Error(`no flow named ${name}`);
    if (version.definition.kind !== 'browser')
      throw new Error(`${name} is an api flow: it has no cookie jar`);
    return engine.captureJar(name, version.definition);
  };
  const run = (input: RunInput, parent?: string) =>
    base.trace(
      'flows.run',
      async (span) => {
        span.set('flows.name', input.name);
        span.set('flows.dry_run', input.dryRun === true);
        const result = await runFlowWith(engine, input);
        span.set('flows.version', result.version);
        span.set('flows.run_id', result.runId);
        span.set('flows.outcome', result.outcome);
        return result;
      },
      parent
    );
  base.side.serve(routeName, flowsHandler({ run, captureJar }));
  return { ...shared, run, captureJar };
};

/** One set of ports per context: the route is served once. */
export const flowsPorts = (base: Base, deps: FlowsDeps): FlowsPorts => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makePorts(base, deps);
  made.set(base, ports);
  return ports;
};

export const flowsContext = (base: Base, deps: FlowsDeps) =>
  behavior<Base>().decorate({ flows: flowsPorts(base, deps) });

export type FlowsContext = ContextOf<ReturnType<typeof flowsContext>>;
