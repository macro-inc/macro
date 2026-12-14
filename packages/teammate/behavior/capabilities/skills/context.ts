/**
 * The skills area's context: the skills the agent has (the package's, as
 * `macro/<name>`) and a run with the real step kit. A subgoal runs on the
 * Claude path (`subgoal.ts`) until the browser's fast loop lands.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Schedules } from '@macro-inc/muppet/utilities/schedules';
import { z } from 'zod';
import packageJson from '../../../package.json' with { type: 'json' };
import { guideFile, guides } from '../../../skills/guides.ts';
import { packageSkills } from '../../../skills/index.ts';
import { parseLines } from '../../context/disk.ts';
import type { Base } from '../../context/index.ts';
import type { Side } from '../../context/side.ts';
import type { BrowserContext } from '../browser/context.ts';
import { readIdentity } from '../identity/index.ts';
import type { MailboxContext } from '../mailbox/index.ts';
import { readLayout, type Scope } from '../memory/config.ts';
import { catalog, forget, prune, recall, remember } from '../memory/index.ts';
import { sideAsk } from '../people/ask.ts';
import {
  copySecret,
  copySecretCode,
  createSecret,
  type Needs as SecretsNeeds,
  searchSecrets,
} from '../secrets/index.ts';
import {
  changesFile,
  configDirectory,
  logStream,
  reflectionsDirectory,
  selfOwner,
  stepRole,
  switchesFile,
  thinkRole,
} from './config.ts';
import type { Skills } from './index.ts';
import type { Kit, MemoryPolicy } from './kit.ts';
import { type Listed, run } from './library.ts';
import { type RoutePorts, route, routeAttributes } from './routing.ts';
import { type Applied, refusal, retimed, SelfChange, tallied } from './self.ts';
import { realKit } from './steps.ts';
import { claudeSubgoal } from './subgoal.ts';
import { parseSkillsConfig, switched } from './switches.ts';
import { runAttributes, tally, traced, workLogLine } from './telemetry.ts';

/** A log line, as far as reading by time needs it. */
const Dated = z.looseObject({ at: z.iso.datetime({ offset: true }) });

/**
 * Extracts default sign-up profile facts from the teammate's configured name
 * and any `## Profile` bullet entries in `identity.md`.
 */
export const profileFromIdentity = (
  name: string,
  identity: string | undefined
): Readonly<Record<string, string>> => {
  const result: Record<string, string> = {};
  const trimmed = name.trim();
  if (trimmed !== '') {
    result.Name = trimmed;
    const parts = trimmed.split(/\s+/);
    const first = parts[0];
    if (first !== undefined && first !== '') result['First name'] = first;
    if (parts.length > 1) result['Last name'] = parts.slice(1).join(' ');
  }
  if (identity !== undefined) {
    let inProfile = false;
    for (const line of identity.split('\n')) {
      const heading = /^#{1,6}\s+(.+?)\s*$/.exec(line);
      if (heading !== null) {
        inProfile = /^profile$/i.test(heading[1] ?? '');
        continue;
      }
      if (!inProfile) continue;
      const entry = /^(?:[-*]\s+)?([^:]{1,40}):\s*(.+?)\s*$/.exec(line.trim());
      if (entry === null) continue;
      const [, rawKey = '', rawValue = ''] = entry;
      const key = rawKey.replace(/^\*\*|\*\*$/g, '').trim();
      const value = rawValue.replace(/^\*\*|\*\*$/g, '').trim();
      if (key !== '' && value !== '') result[key] = value;
    }
  }
  return result;
};

export const skillsContext = (
  base: Base,
  areas: {
    readonly browser: BrowserContext['browser'];
    readonly secrets: SecretsNeeds;
    readonly mailbox: MailboxContext['mailbox'];
    /** Solves the human check on the current page: the captcha area's `solveCaptcha`. */
    readonly captcha: (reason: string) => Promise<boolean>;
    /** How it asks a model one question (`context/side.ts`). */
    readonly side: Side;
    /** The cheap yes/no decision model (Macro's `ai.decide`), for routing. */
    readonly decide: RoutePorts['decide'];
    /** The agent's schedules, which self skills may retime. */
    readonly schedules: Pick<Schedules, 'list' | 'set'>;
    /** The self area's developCharacter, for the develop-character skill. */
    readonly develop: Kit['self']['develop'];
  }
) => {
  const listed: readonly Listed[] = packageSkills.map((skill) => ({
    source: 'macro',
    skill,
  }));
  const ask = sideAsk({
    side: areas.side,
    role: stepRole,
    purpose: 'skills.step',
  });
  const step = areas.browser.step;
  const think = sideAsk({
    side: areas.side,
    role: thinkRole,
    purpose: 'skills.think',
  });
  const { disk, join, clock } = base;
  const changesPath = join(base.state.memory(selfOwner), changesFile);
  /** JSON lines of a file at or after `since`; a line that isn't JSON with an `at` is skipped. */
  const linesSince = async (
    path: string,
    since: string
  ): Promise<readonly unknown[]> => {
    const start = Temporal.Instant.from(since);
    return parseLines(Dated, await disk.read(path)).filter(
      (entry) =>
        Temporal.Instant.compare(Temporal.Instant.from(entry.at), start) >= 0
    );
  };
  const changesSince = async (since: string) =>
    (await linesSince(changesPath, since)).flatMap((entry) => {
      const change = SelfChange.safeParse(entry);
      return change.success ? [change.data] : [];
    });
  const views = async () =>
    (await areas.schedules.list()).map(({ name, when, schedule, paused }) => ({
      name,
      when,
      schedule,
      paused,
    }));
  /** A week back: what the rate limits count over. */
  const weekAgo = () =>
    clock
      .now()
      .subtract({ hours: 7 * 24 })
      .toString();
  const memory: Kit['self']['memory'] = {
    policy: async () => {
      const layout = await readLayout(base);
      const of = (scope: Scope): MemoryPolicy => {
        const { compactAfterEntries, retentionDays } = layout[scope];
        return {
          ...(compactAfterEntries === undefined ? {} : { compactAfterEntries }),
          ...(retentionDays === undefined ? {} : { retentionDays }),
        };
      };
      return {
        identity: of('identity'),
        people: of('people'),
        notes: of('notes'),
        projects: of('projects'),
      };
    },
    catalog: (scope) => catalog(base, { scope }),
    recall: (scope, id) => recall(base, { scope, id }),
    remember: async (scope, entry) =>
      (await remember(base, { scope, ...entry })).id,
    forget: (scope, id) => forget(base, { scope, id }),
    prune: () => prune(base),
  };
  const self = {
    memory,
    develop: areas.develop,
    history: async (since: string) => ({
      since,
      skills: tallied(await linesSince(base.log.file(logStream), since)),
      changes: await changesSince(since),
    }),
    note: async (name: string, markdown: string) => {
      if (!/^[a-z0-9][a-z0-9-]{0,63}$/.test(name))
        throw new Error(`note name "${name}": lowercase words and dashes`);
      const directory = join(
        base.state.memory(selfOwner),
        reflectionsDirectory
      );
      await disk.makeDirectory(directory);
      await disk.write(join(directory, `${name}.md`), `${markdown.trim()}\n`);
    },
    think: (task: string, facts: unknown) =>
      think(`${task}\n\nFacts (JSON):\n${JSON.stringify(facts)}`),
    schedules: views,
    propose: async (
      proposal: Parameters<Kit['self']['propose']>[0]
    ): Promise<Applied> => {
      const now = clock.now();
      const schedules = await views();
      const reason = refusal(proposal, {
        schedules,
        changes: await changesSince(weekAgo()),
        now,
      });
      const id = crypto.randomUUID();
      const record = (outcome: 'applied' | 'refused', why?: string) =>
        disk.append(
          changesPath,
          `${JSON.stringify({
            id,
            at: now.toString(),
            kind: proposal.kind,
            target: proposal.name,
            why: proposal.why,
            cause: proposal.cause,
            outcome,
            ...(why === undefined ? {} : { reason: why }),
          })}\n`
        );
      const current = schedules.find((view) => view.name === proposal.name);
      if (reason !== undefined || current === undefined) {
        const why = reason ?? `no schedule "${proposal.name}"`;
        await record('refused', why);
        return { kind: 'refused', reason: why };
      }
      const set = await areas.schedules.set(
        proposal.name,
        retimed(current.schedule, proposal.timing)
      );
      if (set.kind === 'invalid') {
        await record('refused', set.error);
        return { kind: 'refused', reason: set.error };
      }
      await record('applied');
      return { kind: 'applied', id };
    },
  };
  const kit = realKit({
    step,
    fillSecret: areas.browser.fillSecret,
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
            password: { generated: true },
          })
        ).item,
    },
    mailbox: areas.mailbox,
    clock: base.clock,
    self,
    profile: async () =>
      profileFromIdentity(
        base.config.identity.name,
        await readIdentity(base).catch(() => undefined)
      ),
  });
  const switchesPath = base.join(
    base.config.root,
    configDirectory,
    switchesFile
  );
  const listedGuides = guides.map((guide) => ({
    ...guide,
    file: guideFile(base.join, guide),
  }));
  const skills: Skills = {
    all: () => listed,
    guides: () => listedGuides,
    // Read on every use, so the owner's switch takes effect without a restart.
    list: async () =>
      switched(
        listed,
        parseSkillsConfig(await base.disk.read(switchesPath), switchesPath)
      ),
    // One span per routing, with how it went; a wake never waits on it long.
    suggest: (wake) =>
      base.trace('skill.route', async (span) => {
        const listed = await skills.list();
        const routed = await route(
          listed,
          { decide: areas.decide, sleep: base.clock.sleep },
          wake
        );
        const asked = listed.filter((each) => each.off === undefined).length;
        for (const [key, value] of Object.entries(
          routeAttributes(routed, asked)
        ))
          span.set(key, value);
        // The package version too: a routed skill that never ran is then told apart from one this version lacks.
        span.set('skill.route.version', packageJson.version);
        return routed.kind === 'chosen' ? routed.skills : [];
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
