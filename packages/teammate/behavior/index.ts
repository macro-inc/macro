/**
 * The agent's whole behavior: its context, where its events come from, what it
 * can do, and what happens when an event fires. Each area's context is made
 * once here, and its sources, capabilities and handlers are given it.
 */
import type { Agent } from '@macro-inc/muppet/core/agent';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import type { Module } from '@macro-inc/muppet/core/capability';
import type { Script as ScriptOf } from '@macro-inc/muppet/core/code';
import { boot } from '@macro-inc/muppet/utilities/boot';
import { fileStore, scheduling } from '@macro-inc/muppet/utilities/schedules';
import packageJson from '../package.json' with { type: 'json' };
import { budgetOwner, fileCreditsTold } from './agent/budget.ts';
import { filePausedReplies } from './agent/paused.ts';
import {
  fileRestoredCursor,
  type RestoredAnswer,
  restoredSource,
} from './agent/restored.ts';
import { type Wakes, wakes as wakeRegistry } from './agent/wakes.ts';
import { aboutContext } from './capabilities/about/context.ts';
import {
  type AboutNeeds,
  aboutCapabilities,
} from './capabilities/about/index.ts';
import { accountManagerContext } from './capabilities/account-manager/context.ts';
import { accountManagerCapabilities } from './capabilities/account-manager/index.ts';
import { approvalsContext } from './capabilities/approvals/context.ts';
import {
  type Needs as ApprovalsNeeds,
  approvalsCapabilities,
} from './capabilities/approvals/index.ts';
import { browserContext } from './capabilities/browser/context.ts';
import { browserCapabilities } from './capabilities/browser/index.ts';
import type { CallSessions } from './capabilities/calls/brain.ts';
import { callsContext } from './capabilities/calls/context.ts';
import { callsCapabilities } from './capabilities/calls/index.ts';
import { captchaContext } from './capabilities/captcha/context.ts';
import {
  captchaCapabilities,
  solveCaptcha,
} from './capabilities/captcha/index.ts';
import { type ChatContext, chatContext } from './capabilities/chat/context.ts';
import { chatCapabilities } from './capabilities/chat/index.ts';
import { credentialsContext } from './capabilities/credentials/context.ts';
import { credentialsCapabilities } from './capabilities/credentials/index.ts';
import {
  type FlowsContext,
  flowsContext,
} from './capabilities/flows/context.ts';
import { flowsCapabilities } from './capabilities/flows/index.ts';
import { showFlows } from './capabilities/flows/section.ts';
import { gitCapabilities } from './capabilities/git/index.ts';
import { committer } from './capabilities/heartbeat/committer.ts';
import { logs } from './capabilities/heartbeat/config.ts';
import { heartbeatContext } from './capabilities/heartbeat/context.ts';
import {
  counted,
  restartPending,
  wakesBusy,
} from './capabilities/heartbeat/idle-restart.ts';
import { heartbeatCapabilities } from './capabilities/heartbeat/index.ts';
import {
  commitOf,
  repositoryOf,
  restartPortsOf,
} from './capabilities/heartbeat/live.ts';
import {
  nextWakeReporter,
  type ReportNextWake,
} from './capabilities/heartbeat/next-wake.ts';
import { identityCapabilities } from './capabilities/identity/index.ts';
import {
  wakes as wakeDigest,
  wakesDirectory,
} from './capabilities/jobs/wakes.ts';
import { laterContext } from './capabilities/later/context.ts';
import type { LaterContext } from './capabilities/later/index.ts';
import { cancelJob, laterCapabilities } from './capabilities/later/index.ts';
import { listeningContext } from './capabilities/listening/context.ts';
import { listeningCapabilities } from './capabilities/listening/index.ts';
import { mailboxContext } from './capabilities/mailbox/context.ts';
import { mailboxCapabilities } from './capabilities/mailbox/index.ts';
import { mcpContext } from './capabilities/mcp/context.ts';
import { mcpCapabilities } from './capabilities/mcp/index.ts';
import { memoryCapabilities } from './capabilities/memory/index.ts';
import { migrationsContext } from './capabilities/migrations/context.ts';
import { migrationsCapabilities } from './capabilities/migrations/index.ts';
import { patchesSection } from './capabilities/patches/boot.ts';
import { patchesContext } from './capabilities/patches/context.ts';
import { patchesCapabilities } from './capabilities/patches/index.ts';
import {
  type PeopleContext,
  peopleContext,
} from './capabilities/people/context.ts';
import { peopleCapabilities } from './capabilities/people/index.ts';
import { profileContext } from './capabilities/profile/context.ts';
import {
  listVoices,
  profileCapabilities,
  sendVoiceSamples,
  setVoice,
} from './capabilities/profile/index.ts';
import { screenContext } from './capabilities/screen/context.ts';
import { secretsContext } from './capabilities/secrets/context.ts';
import {
  readSecret,
  type Needs as SecretsNeeds,
  secretsCapabilities,
  storeSecret,
} from './capabilities/secrets/index.ts';
import { selfContext } from './capabilities/self/context.ts';
import {
  developCharacter,
  selfCapabilities,
} from './capabilities/self/index.ts';
import {
  type SettingsContext,
  settingsContext,
} from './capabilities/settings/context.ts';
import { settingsCapabilities } from './capabilities/settings/index.ts';
import { skillsContext } from './capabilities/skills/context.ts';
import {
  type SkillsContext,
  showSkills,
  skillsCapabilities,
} from './capabilities/skills/index.ts';
import { catalogEntries } from './capabilities/skills/library.ts';
import { statusContext } from './capabilities/status/context.ts';
import {
  type SteerPorts,
  steerContext,
  steerPorts,
} from './capabilities/steer/context.ts';
import {
  type SteerNeeds,
  steerCapabilities,
  steerJob,
} from './capabilities/steer/index.ts';
import { telemetryContext } from './capabilities/telemetry/context.ts';
import {
  failuresAt,
  telemetryOwner,
} from './capabilities/telemetry/failures.ts';
import { telemetryCapabilities } from './capabilities/telemetry/index.ts';
import { dailyFile, rollupRules } from './capabilities/telemetry/rollup.ts';
import { toolsContext } from './capabilities/tools/context.ts';
import { toolsCapabilities } from './capabilities/tools/index.ts';
import { workLogContext } from './capabilities/work-log/context.ts';
import { logWork, workLogCapabilities } from './capabilities/work-log/index.ts';
import type { Answer } from './context/harness.ts';
import type { Base } from './context/index.ts';
import { unclaimed } from './context/own.ts';
import { settingsSection } from './context/settings.ts';
import type { Side, SideRun } from './context/side.ts';
import { showAbout } from './events/handlers/about.ts';
import {
  approvalsHandlers,
  noteApprovals,
} from './events/handlers/approvals.ts';
import { callsHandlers } from './events/handlers/calls.ts';
import { chatHandlers } from './events/handlers/chat.ts';
import { credentialsHandlers } from './events/handlers/credentials.ts';
import { diagnosisHandlers } from './events/handlers/diagnose.ts';
import { failureHandlers } from './events/handlers/failures.ts';
import { heartbeatHandlers } from './events/handlers/heartbeat.ts';
import { showIdentity } from './events/handlers/identity.ts';
import { laterHandlers, showTasks } from './events/handlers/later.ts';
import { lifecycleHandlers } from './events/handlers/lifecycle.ts';
import { listeningHandlers } from './events/handlers/listening.ts';
import { mailboxHandlers } from './events/handlers/mailbox.ts';
import { migrationsHandlers } from './events/handlers/migrations.ts';
import { patchesHandlers } from './events/handlers/patches.ts';
import { peopleHandlers, showPeople } from './events/handlers/people.ts';
import { sectionsInOrder } from './events/handlers/prompt.ts';
import { restoredHandlers } from './events/handlers/restored.ts';
import { screenHandlers } from './events/handlers/screen.ts';
import { noteAccess, secretsHandlers } from './events/handlers/secrets.ts';
import { selfHandlers } from './events/handlers/self.ts';
import { statusHandlers } from './events/handlers/status.ts';
import { showJobs } from './events/handlers/steer.ts';
import { teammateEventsHandlers } from './events/handlers/teammate-events.ts';
import { telemetryHandlers } from './events/handlers/telemetry.ts';
import { approvalsSources } from './events/sources/approvals.ts';
import { callsSources } from './events/sources/calls.ts';
import { chatSources } from './events/sources/chat.ts';
import { credentialsSources } from './events/sources/credentials.ts';
import { listeningSources } from './events/sources/listening.ts';
import { mailboxSources } from './events/sources/mailbox.ts';
import { screenSources } from './events/sources/screen.ts';
import { secretsSources } from './events/sources/secrets.ts';
import { teammateEventsSources } from './events/sources/teammate-events.ts';

/** The owner of the schedules' state. */
const schedulesOwner = 'schedules';
const schedulesFile = 'schedules.json';
/** The owner of the boot record: per computer, never committed. */
const bootOwner = 'boot';
const bootRecordFile = 'record.json';
const cleanStopFile = 'clean-stop.json';

export const assistant = (
  base: Base,
  agent: Agent,
  /** How areas ask a model one question, outside a wake (`context/side.ts`). */
  side: Side,
  /** What a call's brain, a Pi session, is opened on. */
  callSessions: CallSessions,
  /** How areas hand a model a short run with their own tools (`context/side.ts`). */
  sideRun: SideRun,
  /** The agent's own capabilities, from its repository (`context/own.ts`). */
  own: readonly Module[],
  /** Restarts the agent onto code that landed; none outside a supervisor. */
  restart: (() => Promise<void>) | undefined,
  /** Which wake ran for which event: the agent's process passes the one its agent reports to. */
  wakes: Wakes = wakeRegistry(),
  /** Tells the control plane the next scheduled wake, so a hibernated computer is woken for it. */
  reportNextWake: ReportNextWake,
  /** The harness's transitions back to AI credits after a cursor (`readRestored`). */
  readRestored: (after: string | undefined) => Promise<Answer<RestoredAnswer>>,
  /** Notes for running jobs, and which wakes run: the agent's process passes the ones its agent uses. */
  steerOn: SteerPorts = steerPorts(base)
) => {
  // Outgoing chat checks the agent's own function names, known once the
  // catalog below is built.
  let functionNames: readonly string[] = [];
  // Notes for running jobs, and which wakes run, on the agent's disk.
  const steer = steerContext(steerOn);
  // How the agent behaves where its code decides: read by chat, calls and mail.
  const settings = settingsContext(base);
  const chat = chatContext(base, () => functionNames);
  const chatEvents = chatSources(chat.decorations);
  const scheduled = scheduling({
    store: fileStore({
      file: base.join(base.state.memory(schedulesOwner), schedulesFile),
      files: base.files,
    }),
    clock: base.clock,
    tz: base.config.timeZone,
    nextWake: nextWakeReporter({ reportNextWake, log: base.log }),
  });
  // Why the process is up, once per boot: first boot, restart, crash, update.
  const bootRecord = base.join(base.state.run(bootOwner), bootRecordFile);
  const booted = boot({
    files: base.files,
    record: bootRecord,
    cleanStop: base.join(base.state.run(bootOwner), cleanStopFile),
    clock: base.clock,
    versions: { runtime: packageJson.version },
    id: () => crypto.randomUUID(),
  });
  // The agent's patches to its libraries, as this boot's launcher laid them.
  const patches = patchesContext(base);
  // Other areas hand the heartbeat their snapshot sections and prune rules here.
  const heartbeat = heartbeatContext(base, {
    sections: [
      async () => settingsSection(base.config.unknownSettings),
      async () => patchesSection(await patches.decorations.patches.booted()),
    ],
    // Two weeks of failures and wakes, then one line a day each.
    prune: rollupRules({
      failures: failuresAt(base.state, base.join),
      wakes: base.join(base.state.jobs, wakesDirectory),
      daily: base.join(base.state.memory(telemetryOwner), dailyFile),
      days: base.config.keep.detailDays,
    }),
    restart,
    // What a restart onto landed code waits for: every wake (a job's run is
    // one), and a call, whose process outlives a restart but reaches Macro
    // and its speech through this process's relay. `calls` is made below;
    // this runs only once it is.
    busy: [
      async () => wakesBusy(await steerOn.running.all()),
      async () => {
        const joins = await calls.decorations.calls.watcher.ports.joins();
        return joins.length === 0
          ? undefined
          : `${counted(joins.length, 'call')} live`;
      },
    ],
  });
  // The one committer of what the library writes to the repository (jobs,
  // digests, each area's records; never the agent's own changes, which it
  // commits with git's commit): batched and paced, under the same git lock
  // as every commit.
  // Only the agent's own process asks it: a script's process ends too soon.
  const repositoryNeeds = () => ({
    ...base,
    ...heartbeat.decorations,
    schedules: scheduled.decorations.schedules,
    chat: chat.decorations.chat,
  });
  const repository = () => repositoryOf(repositoryNeeds());
  const commits = committer({
    // After each, HEAD is checked against the boot (`commitOf`).
    commit: (message) => commitOf(repositoryNeeds())(message),
    clock: base.clock,
    // The log is where the committer reports; a line that can't be written
    // has nowhere else to go, and must not reject unobserved.
    log: (line) => {
      base.log.event(logs.heartbeat, { line }).catch(() => undefined);
    },
  });
  // A task handed over from a reply or a call is a wake of its own, later.
  const later = laterContext(
    base,
    chat.decorations.chat,
    chat.decorations.receipts,
    heartbeat.decorations.heartbeat.lock,
    bootRecord,
    steerOn
  );
  // What the agent is doing, as a line in Macro: its wakes tell it through
  // the agent (`index.ts`), its scripts and areas through `context.status`.
  const status = statusContext(base, {
    schedules: scheduled.decorations.schedules,
    jobs: later.decorations.jobs,
    catalog: () => functionNames,
    side,
    listeningUntil: () => listening.decorations.listeningUntil(),
  });
  const people = peopleContext(base, chat.decorations, side);
  const workLog = workLogContext(base, later.decorations.jobs);
  // The agent's own face, name, role and voice in Macro.
  const profile = profileContext(base);
  const ownProfile = {
    trace: base.trace,
    ...profile.decorations,
    chat: chat.decorations.chat,
    receipts: chat.decorations.receipts,
    typing: chat.decorations.typing,
  };
  const calls = callsContext(base, {
    workNote: (row) => logWork({ workLog: workLog.decorations.workLog }, row),
    chat: chat.decorations.chat,
    work: later.decorations.work,
    people: people.decorations.people,
    side,
    sessions: callSessions,
    jobs: {
      digest: async (id) =>
        (await later.decorations.jobs.list()).digests.find(
          (digest) => digest.id === id
        ),
      steer: async (taskId, text) =>
        (await steerJob({ steer: steerOn }, { taskId, text })).running,
      cancel: async (taskId, who) =>
        (
          await cancelJob(later.decorations, {
            taskId,
            reason: { by: 'call', note: who },
          })
        ).status,
    },
    voices: {
      list: () => listVoices(ownProfile),
      set: (voice) => setVoice(ownProfile, { voice }),
      samples: (input) => sendVoiceSamples(ownProfile, input),
    },
  });
  const callsEvents = callsSources({ ...base, ...calls.decorations });
  const tools = toolsContext(base);
  const screen = screenContext(base);
  const screenEvents = screenSources({
    ...screen.decorations,
    clock: base.clock,
  });
  const secrets = secretsContext(base, scheduled.decorations.schedules);
  const approvals = approvalsContext(base, scheduled.decorations.schedules);
  const approvalsEvents = approvalsSources(approvals.decorations);
  const secretsEvents = secretsSources(secrets.decorations);
  // Values the browser reads (saveToVault) or injects (fillSecret) stay in this process.
  const browser = browserContext(
    base,
    side,
    (input) => storeSecret({ ...base, ...secrets.decorations }, input),
    (input) => readSecret({ ...base, ...secrets.decorations }, input)
  );
  const captcha = captchaContext(base, browser.decorations.browser, sideRun);
  // Flows run in this process: their vault items and cookie jars stay here.
  const flows = flowsContext(base, {
    secrets: { ...base, ...secrets.decorations },
    work: later.decorations.work,
    browser: browser.decorations.browser,
  });
  const credentials = credentialsContext(base);
  const credentialsEvents = credentialsSources(credentials.decorations);
  const accountManager = accountManagerContext(base);
  // A session starting or ending goes up with the status line at once.
  const listening = listeningContext(base, () =>
    status.decorations.status.refresh()
  );
  const listeningEvents = listeningSources(listening.decorations);
  const mailbox = mailboxContext(base);
  const mcp = mcpContext(base);
  // Answers to brain migrations are committed under the same git lock, and
  // the agent restarts onto them once nothing runs, as onto a landing.
  const migrations = migrationsContext(
    base,
    repository,
    heartbeat.decorations.heartbeat.restart === undefined
      ? undefined
      : restartPending(
          restartPortsOf({
            ...base,
            ...heartbeat.decorations,
            schedules: scheduled.decorations.schedules,
          })
        )
  );
  // A skill's steps go through the areas above: the browser, the vault,
  // the mailbox, and the human-check solver.
  const self = selfContext(base);
  const skills = skillsContext(base, {
    browser: browser.decorations.browser,
    secrets: { ...base, ...secrets.decorations },
    mailbox: mailbox.decorations.mailbox,
    captcha: async (reason) => {
      const answer = await solveCaptcha(
        {
          ...base,
          ...captcha.decorations,
          ...later.decorations,
          ...status.decorations,
        },
        { reason }
      );
      return answer.outcome === 'solved' || answer.outcome === 'noChallenge';
    },
    side,
    decide: chat.decorations.chat.decide,
    schedules: scheduled.decorations.schedules,
    // A self skill proposes; the self area's gates decide and land.
    develop: async (change) => {
      const landed = await developCharacter(
        {
          ...base,
          ...heartbeat.decorations,
          schedules: scheduled.decorations.schedules,
          chat: chat.decorations.chat,
          jobs: later.decorations.jobs,
          commits,
          ...self.decorations,
        },
        change
      );
      return landed.status === 'landed'
        ? { kind: 'landed', sha: landed.sha }
        : { kind: 'refused', reason: landed.reason };
    },
  });
  const telemetry = telemetryContext(base);
  const mailboxEvents = mailboxSources(mailbox.decorations);
  // The server's per-agent event log; each area moves its events onto it.
  const teammateEvents = teammateEventsSources(base);
  // The budget's bookkeeping, in its `run` bucket: who heard the paused
  // line, when the owner heard credits ran out, and the last
  // `usage.restored` handled.
  const budgetBucket = base.state.run(budgetOwner);
  const replies = filePausedReplies({
    disk: base.disk,
    join: base.join,
    directory: budgetBucket,
  });
  const creditsTold = fileCreditsTold({
    disk: base.disk,
    join: base.join,
    directory: budgetBucket,
  });
  const restoredCursor = fileRestoredCursor({
    disk: base.disk,
    join: base.join,
    directory: budgetBucket,
  });
  /** How many times credits came back in this process: a run refused before then isn't paused (`hold`). */
  const restores = { count: 0 };
  // Asked at boot, then each minute only while something waits on credits.
  const restored = restoredSource({
    read: readRestored,
    cursor: restoredCursor,
    held: async () =>
      (await creditsTold.read()) !== undefined ||
      (await replies.told()).length > 0 ||
      (await later.decorations.jobs.list()).digests.some(
        ({ status }) => status === 'paused'
      ),
    sleep: base.clock.sleep,
    log: (entry) => base.log.event('wakes', entry),
  });
  // What the agent is and can do, read from the areas above.
  const about = aboutContext(base, {
    mailbox: mailbox.decorations.mailbox,
    jobs: later.decorations.jobs,
    schedules: scheduled.decorations.schedules,
    mcp: mcp.decorations.mcp,
    secrets: secrets.decorations.secrets,
    screen: screen.decorations.screen,
    skills: skills.decorations.skills,
    credits: creditsTold,
    own,
  });
  const built = behavior()
    .decorate(base)
    .decorate({
      agent,
      wakes,
      callNotes: calls.decorations.calls.notesFor,
      paused: {
        ...replies,
        chat: chat.decorations.chat,
        log: base.log,
        clock: base.clock,
        timeZone: base.config.timeZone,
        owner: base.config.owner,
      },
      restores,
      restoring: {
        replies,
        credits: creditsTold,
        cursor: restoredCursor,
        chat: chat.decorations.chat,
      },
    })
    .use(failureHandlers({ version: packageJson.version }))
    .use(booted)
    .use(lifecycleHandlers(booted))
    .use(patches)
    .decorate({ commits })
    // The runtime's `ended(run)` port: every wake's line, and a job's run cost.
    .decorate({
      wakeDigest: wakeDigest({
        disk: base.disk,
        join: base.join,
        directory: base.join(base.state.jobs, wakesDirectory),
        jobs: later.decorations.jobs,
        commits,
      }),
    })
    .use(steer)
    .use(scheduled)
    .use(status)
    .use(statusHandlers(booted))
    .use(settings)
    // Before chat and the mailbox: their sends check contact_outsider through it.
    .use(approvals)
    .use(chat)
    .use(chatEvents)
    .use(chatCapabilities)
    .use(chatHandlers(chatEvents, scheduled))
    .use(identityCapabilities)
    .use(profile)
    .use(profileCapabilities)
    .use(memoryCapabilities)
    .use(later)
    .use(laterCapabilities)
    .use(laterHandlers(chatEvents, scheduled, booted, later.sources.digests))
    .use(restoredHandlers(restored))
    .use(people)
    .use(peopleCapabilities)
    .use(peopleHandlers())
    .use(heartbeat)
    .use(heartbeatCapabilities)
    .use(gitCapabilities)
    // Its changes commit through the agent's own git, so after the heartbeat.
    .use(settingsCapabilities)
    .use(self)
    .use(patchesCapabilities)
    .use(patchesHandlers(booted))
    .use(selfCapabilities)
    .use(selfHandlers(scheduled))
    .use(heartbeatHandlers(scheduled, heartbeat))
    .use(tools)
    .use(toolsCapabilities)
    .use(calls)
    .use(callsEvents)
    .use(callsCapabilities)
    .use(callsHandlers(callsEvents))
    .use(browser)
    .use(browserCapabilities)
    .use(captcha)
    .use(captchaCapabilities)
    .use(flows)
    .use(flowsCapabilities)
    .use(screen)
    .use(screenEvents)
    .use(screenHandlers(screenEvents))
    .use(secrets)
    .use(secretsCapabilities)
    .use(secretsEvents)
    .use(secretsHandlers(scheduled, secretsEvents))
    .use(approvalsCapabilities)
    .use(approvalsEvents)
    .use(approvalsHandlers(scheduled, approvalsEvents))
    .use(credentials)
    .use(credentialsEvents)
    .use(credentialsCapabilities)
    .use(credentialsHandlers(credentialsEvents))
    .use(accountManager)
    .use(accountManagerCapabilities)
    .use(listening)
    .use(listeningEvents)
    .use(listeningCapabilities)
    .use(listeningHandlers(listeningEvents))
    .use(mailbox)
    .use(mailboxEvents)
    .use(mailboxCapabilities)
    .use(about)
    .use(aboutCapabilities)
    .use(mcp)
    .use(mcpCapabilities)
    .use(migrations)
    .use(migrationsCapabilities)
    .use(
      migrationsHandlers(
        scheduled,
        booted,
        migrations.sources.migrationsAvailable
      )
    )
    .use(workLog)
    .use(workLogCapabilities)
    .use(skills)
    .use(skillsCapabilities)
    .use(telemetry)
    .use(telemetryCapabilities)
    .use(telemetryHandlers(telemetry))
    .use(diagnosisHandlers(telemetry))
    .use(steerCapabilities)
    .use(mailboxHandlers(mailboxEvents))
    .use(teammateEvents)
    .use(teammateEventsHandlers(teammateEvents))
    // What every wake's system prompt ends with, after the charter, always in this order.
    .use(
      sectionsInOrder<
        Base &
          LaterContext &
          PeopleContext &
          ChatContext &
          SecretsNeeds &
          ApprovalsNeeds &
          SkillsContext &
          SteerNeeds &
          AboutNeeds &
          SettingsContext &
          FlowsContext
      >([
        showIdentity,
        showAbout,
        showTasks,
        showJobs,
        showPeople,
        noteAccess,
        noteApprovals,
        showSkills,
        showFlows,
      ])
    );
  // Each skill is in the catalog by its full name, for describe; the
  // always-shown list carries only the skills module's line.
  const withSkills = catalogEntries(
    skills.decorations.skills.all(),
    skills.decorations.skills.guides()
  ).reduce((behavior, entry) => behavior.capability(entry), built);
  // The agent's own capabilities join the catalog beside the package's.
  const withOwn = unclaimed(withSkills.capabilities, own).reduce(
    (behavior, capability) => behavior.capability(capability),
    withSkills
  );
  functionNames = Object.values(withOwn.capabilities).flatMap((capability) =>
    capability.kind === 'module' ? Object.keys(capability.functions) : []
  );
  return withOwn;
};

export type Assistant = ReturnType<typeof assistant>;

/** The agent's context: what every capability function, the package's or its own, is given first. */
export type Context = ContextOf<Assistant>;

/** What a script's `main` is given: every script annotates it with this, so `context` is the agent's. */
export type Script = ScriptOf<Context>;
