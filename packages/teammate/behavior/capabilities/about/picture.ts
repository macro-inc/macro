/**
 * What a teammate is and can do, worked out from its live state: each part
 * is read from the area that owns it, at once, each within its own time.
 * Only what is there is listed; a part that is off, not set up or can't be
 * read now goes under `unavailable` with why, never as a guess. Nothing in
 * it is a secret: names, counts, addresses and settings only.
 */
import { modelName } from '../../agent/pi/models.ts';
import type { Roles } from '../../agent/roles.ts';
import { maskSecrets } from '../../redaction/index.ts';

/** Who drives the computer's screen now. */
export type ScreenHolder =
  | { readonly kind: 'you' }
  | { readonly kind: 'person'; readonly name: string | undefined };

/** Whether the team's password vault takes the agent. */
export type VaultAccess =
  | { readonly kind: 'open' }
  | { readonly kind: 'closed'; readonly why: string };

/** One of the agent's tasks, as it stands. */
export type TaskLine = { readonly label: string; readonly status: string };

/** One schedule of the agent's own, and when it next fires. */
export type ScheduleLine = {
  readonly name: string;
  readonly next: string | null;
};

/** One connected app or MCP server. */
export type AppLine = { readonly name: string; readonly kind: string };

/** One capability the agent wrote itself, and whether a test is beside it. */
export type OwnLine = { readonly name: string; readonly tested: boolean };

/** Where each part of the picture is read from. Each may throw or be slow. */
export type AboutPorts = {
  readonly ownerName: () => Promise<string | undefined>;
  readonly teamName: () => Promise<string | undefined>;
  /** Whether the agent has written who it is (or was described at invite). */
  readonly identityWritten: () => Promise<boolean>;
  /** Whether its browser answers now. */
  readonly browserReady: () => Promise<boolean>;
  readonly screen: () => Promise<ScreenHolder>;
  readonly mailbox: () => Promise<{
    readonly address: string;
    readonly notice: string | undefined;
  }>;
  readonly tasks: () => Promise<readonly TaskLine[]>;
  readonly schedules: () => Promise<readonly ScheduleLine[]>;
  readonly apps: () => Promise<readonly AppLine[]>;
  readonly vault: () => Promise<VaultAccess>;
  readonly spentToday: () => Promise<number>;
  /** Whether the owner was told AI credits ran out, and that hasn't lifted. */
  readonly pausedForCredits: () => Promise<boolean>;
  readonly skills: () => Promise<readonly string[]>;
  /** The capabilities it wrote itself (`capabilities/<name>/`). */
  readonly ownCapabilities: () => Promise<readonly OwnLine[]>;
  /** The voice its calls speak with, `aura-2-<voice>-<language>`. */
  readonly voice: () => Promise<string>;
};

/** What is known without asking anything. */
export type AboutFacts = {
  readonly me: string;
  readonly name: string;
  readonly owner: string;
  readonly root: string;
  readonly roles: Roles;
  readonly budget: { readonly perRunUsd: number; readonly perDayUsd: number };
};

/** A part that isn't there now, and why, in words for the agent. */
export type Unavailable = { readonly part: string; readonly why: string };

/** The whole picture, as `aboutMe` returns it. */
export type AboutMe = {
  readonly you: {
    readonly id: string;
    readonly name: string;
    /** False until you have written who you are with writeIdentity. */
    readonly identityWritten?: boolean;
    /** The voice your calls speak with; change it with setVoice. */
    readonly voice?: string;
  };
  readonly owner: { readonly id: string; readonly name?: string };
  readonly team?: { readonly name: string };
  readonly computer: {
    readonly browser?: 'ready' | 'not running';
    readonly screen?: string;
    readonly files: string;
  };
  readonly email?: { readonly address: string; readonly notice?: string };
  /** What you work with in Macro, through your capabilities and the SDK. */
  readonly macro: readonly string[];
  readonly tasks?: readonly TaskLine[];
  readonly schedules?: readonly ScheduleLine[];
  readonly connectedApps?: readonly AppLine[];
  readonly passwords?: string;
  readonly models: Readonly<Record<string, string>>;
  readonly budget: {
    readonly perRunUsd: number;
    readonly perDayUsd: number;
    readonly spentTodayUsd?: number;
    readonly pausedForCredits?: boolean;
    readonly whenOutOfCredits: string;
  };
  readonly skills?: readonly string[];
  /** The capabilities you wrote yourself; `myCapabilities` has their functions and tests. */
  readonly yourCapabilities?: readonly OwnLine[];
  /** How to fix a bug in a library you run on. */
  readonly yourLibraries: string;
  /** What is yours to change, and the few lines that aren't. */
  readonly yoursToChange: string;
  readonly askYourOwner: string;
  readonly unavailable: readonly Unavailable[];
};

/** How long one part may take before it is left out as unavailable. */
export const partTimeoutMs = 5_000;

/** Macro, as every teammate works in it: its own account's SDK. */
export const macroAreas = [
  'documents',
  'channels and DMs',
  'tasks',
  'calendar',
  'databases',
  'search across Macro',
] as const;

export const whenOutOfCredits =
  'When your owner is out of AI credits your runs stop: your owner is told once, people who message you get a short line, and you carry on by yourself once credits are back.';

export const yourLibraries =
  'When a bug in a library you run on (@macro-inc/teammate, @macro-inc/muppet or another installed package) blocks you, patch it: patchLibrary, then recordPatch, then land the branch (the patch-library skill has the steps). A patch takes effect at your next restart, and one that no longer applies after an update is left off and shown to you. Never package.json or build config.';

export const yoursToChange =
  'Your computer and your brain are yours. When something is in your way, change it: fork or patch a library (yourLibraries), write a capability or skill, install and configure any program, other coding agents included (the home-manager skill keeps it declared and reversible), change your settings, face, name, role and voice, run experiments, build something new. Keep it reversible: a branch, commits, a Home Manager generation. The only hard lines: what is your owner\'s to approve waits for their yes (askYourOwner), and secrets follow the vault rules.';

export const askYourOwner =
  'DM your owner (dmOwner) before an action "When you need your owner" lists, unless they asked for it, and for what only they have (a phone number, card or ID check, their own accounts); decide everything else yourself.';

/** The longest reason given for a missing part. */
const reasonLength = 160;

/**
 * Why a part couldn't be read, in a sentence: the error's message, with
 * addresses left out and secrets masked, and kept short.
 */
const reason = (error: unknown): string => {
  const message = error instanceof Error ? error.message : String(error);
  const text = maskSecrets(
    message.replace(/https?:\/\/\S+/g, '<address>')
  ).value.trim();
  return text.length > reasonLength
    ? `${text.slice(0, reasonLength - 1)}…`
    : text || 'could not be read';
};

export type Settled<Value> =
  | { readonly kind: 'ok'; readonly value: Value }
  | { readonly kind: 'unavailable'; readonly why: string };

/** `read`'s answer, or why it isn't there: it threw or took longer than `timeoutMs`. */
export const within = <Value>(
  read: () => Promise<Value>,
  timeoutMs: number
): Promise<Settled<Value>> => {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const timedOut = new Promise<Settled<Value>>((resolve) => {
    timer = setTimeout(
      () => resolve({ kind: 'unavailable', why: "didn't answer in time" }),
      timeoutMs
    );
  });
  const answered = (async (): Promise<Settled<Value>> => {
    try {
      return { kind: 'ok', value: await read() };
    } catch (error) {
      return { kind: 'unavailable', why: reason(error) };
    }
  })();
  return Promise.race([answered, timedOut]).finally(() => clearTimeout(timer));
};

const screenLine = (holder: ScreenHolder): string | undefined => {
  if (holder.kind === 'you') return undefined;
  return `taken over by ${holder.name ?? 'a person'}: hands off until it is handed back`;
};

const vaultLine = (access: VaultAccess): Settled<string> =>
  access.kind === 'open'
    ? {
        kind: 'ok',
        value:
          "your team's vault: search it, and use logins and API keys you have access to (ask your owner with requestSecretAccess for others)",
      }
    : { kind: 'unavailable', why: access.why };

/** Reads every part at once and puts the picture together. */
export const picture = async (
  ports: AboutPorts,
  facts: AboutFacts,
  timeoutMs: number = partTimeoutMs
): Promise<AboutMe> => {
  const [
    ownerName,
    teamName,
    identityWritten,
    browserReady,
    screen,
    mailbox,
    tasks,
    schedules,
    apps,
    vault,
    spentToday,
    paused,
    skills,
    ownCapabilities,
    voice,
  ] = await Promise.all([
    within(ports.ownerName, timeoutMs),
    within(ports.teamName, timeoutMs),
    within(ports.identityWritten, timeoutMs),
    within(ports.browserReady, timeoutMs),
    within(ports.screen, timeoutMs),
    within(ports.mailbox, timeoutMs),
    within(ports.tasks, timeoutMs),
    within(ports.schedules, timeoutMs),
    within(ports.apps, timeoutMs),
    within(ports.vault, timeoutMs),
    within(ports.spentToday, timeoutMs),
    within(ports.pausedForCredits, timeoutMs),
    within(ports.skills, timeoutMs),
    within(ports.ownCapabilities, timeoutMs),
    within(ports.voice, timeoutMs),
  ]);
  const unavailable: Unavailable[] = [];
  /** The value, or undefined with the part noted as unavailable. */
  const take = <Value>(
    part: string,
    settled: Settled<Value>
  ): Value | undefined => {
    if (settled.kind === 'ok') return settled.value;
    unavailable.push({ part, why: settled.why });
    return undefined;
  };

  const owner = take('owner name', ownerName);
  const team = take('team', teamName);
  const written = take('identity', identityWritten);
  const browser = take('browser', browserReady);
  const holder = browser === undefined ? undefined : take('screen', screen);
  const email = take('email', mailbox);
  const taskLines = take('tasks', tasks);
  const scheduleLines = take('schedules', schedules);
  const appLines = take('connected apps', apps);
  const vaultAccess = take('passwords', vault);
  const passwords =
    vaultAccess === undefined
      ? undefined
      : take('passwords', vaultLine(vaultAccess));
  const spent = take('spent today', spentToday);
  const pausedForCredits = take('credits', paused);
  const skillNames = take('skills', skills);
  const ownLines = take('your capabilities', ownCapabilities);
  const callVoice = take('voice', voice);

  const screenText = holder === undefined ? undefined : screenLine(holder);
  return {
    you: {
      id: facts.me,
      name: facts.name,
      ...(written === undefined ? {} : { identityWritten: written }),
      ...(callVoice === undefined ? {} : { voice: callVoice }),
    },
    owner: {
      id: facts.owner,
      ...(owner === undefined ? {} : { name: owner }),
    },
    ...(team === undefined ? {} : { team: { name: team } }),
    computer: {
      ...(browser === undefined
        ? {}
        : { browser: browser ? 'ready' : 'not running' }),
      ...(screenText === undefined ? {} : { screen: screenText }),
      files: facts.root,
    },
    ...(email === undefined
      ? {}
      : {
          email: {
            address: email.address,
            ...(email.notice === undefined ? {} : { notice: email.notice }),
          },
        }),
    macro: macroAreas,
    ...(taskLines === undefined ? {} : { tasks: taskLines }),
    ...(scheduleLines === undefined ? {} : { schedules: scheduleLines }),
    ...(appLines === undefined ? {} : { connectedApps: appLines }),
    ...(passwords === undefined ? {} : { passwords }),
    models: Object.fromEntries(
      Object.entries(facts.roles).map(([role, { model }]) => [
        role,
        typeof model === 'string' ? model : modelName(model),
      ])
    ),
    budget: {
      perRunUsd: facts.budget.perRunUsd,
      perDayUsd: facts.budget.perDayUsd,
      ...(spent === undefined
        ? {}
        : { spentTodayUsd: Math.round(spent * 100) / 100 }),
      ...(pausedForCredits === undefined ? {} : { pausedForCredits }),
      whenOutOfCredits,
    },
    ...(skillNames === undefined ? {} : { skills: skillNames }),
    ...(ownLines === undefined || ownLines.length === 0
      ? {}
      : { yourCapabilities: ownLines }),
    yourLibraries,
    yoursToChange,
    askYourOwner,
    unavailable,
  };
};
