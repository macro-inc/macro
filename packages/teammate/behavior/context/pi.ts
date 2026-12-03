/**
 * Pi's real ports: its model runtime, pointed at Macro's gateways through
 * the relay, and sessions with nothing discovered. No `~/.pi`, no project
 * files, no extensions but ours, no model catalog fetched: Pi sees only what
 * the wake gives it. Pi has no permission prompts and none is added: every
 * tool a session is given runs without asking.
 */
import { existsSync, mkdirSync } from 'node:fs';
import { InMemoryCredentialStore } from '@earendil-works/pi-ai';
import {
  createAgentSession,
  DefaultResourceLoader,
  ModelRuntime,
  SettingsManager,
} from '@earendil-works/pi-coding-agent';
import type { OpenSession } from '../agent/pi/index.ts';
import { providers, relayPath } from '../agent/pi/models.ts';
import { currentTimeHook, type Now } from '../agent/pi/time.ts';
import type { Relayed } from './index.ts';

/** Pi's retries of a provider's 5xx or hold (`Retry-After`), before the wake fails. */
const providerRetries = 3;

/** A runtime with no credentials, no catalog file and no network of its own. */
export const emptyRuntime = (): Promise<ModelRuntime> =>
  ModelRuntime.create({
    credentials: new InMemoryCredentialStore(),
    modelsPath: null,
    allowModelNetwork: false,
    refreshOnCreate: false,
  });

/**
 * Every provider's built-in models, reached through the relay with its
 * capability as the bearer token: the relay adds the agent's Macro key, and
 * the gateway holds the provider's.
 */
export const relayedRuntime = async (relay: Relayed): Promise<ModelRuntime> => {
  const runtime = await emptyRuntime();
  const base = relay.url.replace(/\/+$/, '');
  for (const provider of providers)
    runtime.registerProvider(provider, {
      baseUrl: `${base}/${relayPath(provider)}`,
      apiKey: relay.token,
      headers: { authorization: `Bearer ${relay.token}` },
    });
  return runtime;
};

/**
 * Opens Pi sessions on `runtime`. `agentDirectory` is Pi's own directory,
 * kept empty: Pi looks in it for resources and finds none. The only skills
 * a session has are the directories in `skills`. Every session's system
 * prompt says what time it is (`time`), as each prompt starts.
 */
export const piSessions = ({
  runtime,
  agentDirectory,
  skills,
  time,
}: {
  readonly runtime: () => Promise<ModelRuntime>;
  readonly agentDirectory: string;
  /** Directories of skills (`<name>/SKILL.md`), listed in each session's system prompt; each must exist. */
  readonly skills: readonly string[];
  readonly time: Now;
}): OpenSession => {
  let made: Promise<ModelRuntime> | undefined;
  return async ({
    cwd,
    systemPrompt,
    model,
    thinking,
    sessionManager,
    tools,
    hooks,
  }) => {
    const missing = skills.filter((directory) => !existsSync(directory));
    if (missing.length > 0)
      throw new Error(`skills_missing: ${missing.join(', ')}`);
    made ??= runtime();
    const modelRuntime = await made;
    const found = modelRuntime.getModel(model.provider, model.id);
    if (found === undefined)
      throw new Error(
        `model_not_found: ${model.provider}/${model.id} is not a model Pi knows`
      );
    mkdirSync(agentDirectory, { recursive: true });
    const settingsManager = SettingsManager.inMemory({
      cacheWarming: 'off',
      compaction: { enabled: true },
      retry: { enabled: true, maxRetries: providerRetries },
    });
    // Discovery looks in its cwd and agentDir: both are our empty
    // directory, never the teammate's repository, whose `.pi` the model
    // could write. With every kind of resource off it loads nothing but
    // the skills it is given.
    const resourceLoader = new DefaultResourceLoader({
      cwd: agentDirectory,
      agentDir: agentDirectory,
      settingsManager,
      noExtensions: true,
      noSkills: true,
      additionalSkillPaths: [...skills],
      noPromptTemplates: true,
      noThemes: true,
      noContextFiles: true,
      systemPrompt,
      appendSystemPrompt: [],
      extensionFactories: [
        { name: 'macro-wake', factory: hooks },
        { name: 'macro-time', factory: currentTimeHook(time) },
      ],
    });
    await resourceLoader.reload();
    const { session } = await createAgentSession({
      cwd,
      agentDir: agentDirectory,
      modelRuntime,
      model: found,
      thinkingLevel: thinking,
      resourceLoader,
      sessionManager,
      settingsManager,
      noTools: 'all',
      tools: tools.map(({ name }) => name),
      customTools: [...tools],
    });
    await session.bindExtensions({});
    return session;
  };
};
