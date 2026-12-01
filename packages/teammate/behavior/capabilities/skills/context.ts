/**
 * The skills area's context: the skills the agent has (the package's, as
 * `macro/<name>`) and a run with the real step kit. A subgoal runs on the
 * Claude path (`subgoal.ts`) until the browser's fast loop lands.
 */
import { query } from '@anthropic-ai/claude-agent-sdk';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import packageJson from '../../../package.json' with { type: 'json' };
import { packageSkills } from '../../../skills/index.ts';
import type { Base } from '../../context/index.ts';
import type { BrowserContext } from '../browser/context.ts';
import type { MailboxContext } from '../mailbox/index.ts';
import { type PeopleClaude, sdkAsk } from '../people/ask.ts';
import {
  copySecret,
  copySecretCode,
  createSecret,
  type Needs as SecretsNeeds,
  searchSecrets,
} from '../secrets/index.ts';
import {
  configDirectory,
  logStream,
  stepModel,
  switchesFile,
} from './config.ts';
import type { Skills } from './index.ts';
import { type Listed, run } from './library.ts';
import { type RoutePorts, route } from './routing.ts';
import { realKit } from './steps.ts';
import { claudeSubgoal } from './subgoal.ts';
import { parseSkillsConfig, switched } from './switches.ts';
import { runAttributes, tally, traced, workLogLine } from './telemetry.ts';

/** Characters a generated password is drawn from. */
const passwordAlphabet =
  'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_=+';
const passwordLength = 24;

/** A strong password, from the platform's cryptographic random source. */
const newPassword = (): string => {
  const bytes = crypto.getRandomValues(new Uint8Array(passwordLength));
  return [...bytes]
    .map((byte) => passwordAlphabet[byte % passwordAlphabet.length] ?? '')
    .join('');
};

export const skillsContext = (
  base: Base,
  areas: {
    readonly browser: BrowserContext['browser'];
    readonly secrets: SecretsNeeds;
    readonly mailbox: MailboxContext['mailbox'];
    /** Solves the human check on the current page: the captcha area's `solveCaptcha`. */
    readonly captcha: (reason: string) => Promise<boolean>;
    /** How it runs Claude Code: as the agent's wakes do. */
    readonly claude: PeopleClaude;
    /** The cheap yes/no decision model (Macro's `ai.decide`), for routing. */
    readonly decide: RoutePorts['decide'];
  }
) => {
  const listed: readonly Listed[] = packageSkills.map((skill) => ({
    source: 'macro',
    skill,
  }));
  const ask = sdkAsk({ query, defaultModel: stepModel, claude: areas.claude });
  const step = areas.browser.step;
  const kit = realKit({
    step,
    subgoal: claudeSubgoal({ step, ask }),
    captcha: areas.captcha,
    ask,
    vault: {
      copy: async (secret) => {
        await ('code' in secret
          ? copySecretCode(areas.secrets, { item: secret.item })
          : copySecret(areas.secrets, secret));
      },
      // The item itself, by team and id, among every item of its name.
      usable: async (item) =>
        (
          await searchSecrets(areas.secrets, { query: item.name, limit: 100 })
        ).some(
          (hit) =>
            hit.teamId === item.teamId &&
            hit.itemId === item.itemId &&
            hit.access === 'usable'
        ),
      newLogin: async ({ name, url, username }) =>
        (
          await createSecret(areas.secrets, {
            name,
            url,
            kind: 'login',
            username,
            password: newPassword(),
          })
        ).item,
    },
    mailbox: areas.mailbox,
    clock: base.clock,
  });
  const switchesPath = base.join(
    base.config.root,
    configDirectory,
    switchesFile
  );
  const skills: Skills = {
    all: () => listed,
    // Read on every use, so the owner's switch takes effect without a restart.
    list: async () =>
      switched(
        listed,
        parseSkillsConfig(await base.disk.read(switchesPath), switchesPath)
      ),
    // One span per routing, with how it went; a wake never waits on it long.
    suggest: (wake) =>
      base.trace('skill.route', async (span) => {
        const routed = await route(
          await skills.list(),
          { decide: areas.decide, sleep: base.clock.sleep },
          wake
        );
        span.set('skill.route.outcome', routed.kind);
        if (routed.kind !== 'chosen') return [];
        span.set('skill.route.chosen', routed.skills.length);
        return routed.skills;
      }),
    // One span per run, each step a child; one work-log line with what it touched.
    run: (request) =>
      base.trace('skill.run', async (span) => {
        const counts = tally();
        const ran = await run(
          await skills.list(),
          traced(kit, base.trace, counts),
          request
        );
        for (const [key, value] of Object.entries(
          runAttributes(ran, counts, packageJson.version)
        ))
          span.set(key, value);
        if (ran.outcome.kind === 'failed') span.fail?.('skill_failed');
        await base.log.event(logStream, workLogLine(ran, counts));
        return ran;
      }),
  };
  return behavior<Base>().decorate({ skills });
};

export type SkillsContext = ContextOf<ReturnType<typeof skillsContext>>;
