/**
 * Holds a run woken by mail to less than any other. A run that read an
 * email can be talked into things by whoever wrote it, so nothing here can
 * change the charter, the code or who the agent is, touch a secret or a vault
 * credential, land or push, change a schedule, post anywhere but the owner's
 * DM, start a call, start a new email, start or steer another run, sign up,
 * click to pay or delete, work the desktop, or open a link that came in the
 * mail. Reading stays open: its mail, its notes, and Macro through the SDK,
 * whose writes (a send, a create, a share, a delete...) are refused. Telling the
 * owner (`dmOwner`) and replying in the mail's own thread (`replyToMyEmail`
 * on the message that woke it) stay open: the owner decides the rest, as the
 * owner's rule has it (confirm before spending money, posting publicly or
 * contacting someone outside).
 *
 * One exception: mail the agent said it expects (`Arrival.expected`, set by
 * Macro only for an open expectation the agent's own sign-up or sign-in
 * registered, from that domain) may be finished with. Its code is read
 * like any mail, and its links on that domain (or a subdomain) may be opened
 * in the browser, and the page's sign-up or confirm button clicked, so that
 * sign-up or sign-in completes. Nothing else is loosened: no payment or
 * deletion, no other domain's link, no `sign-up` skill run, no secret.
 *
 * It's a seatbelt, not a sandbox: it reads the tool call for the shapes a
 * run reaches for (a capability imported or called by name, `bin/agent
 * <function>`, a write to a protected file, a URL), so it stops the plain
 * way and the mistake, not code written to hide a call: a script can still
 * write files, spawn a process or `fetch` by itself, and a site's front page
 * opens even when the mail named it (the agent reaches vendors that way, so
 * a look-alike host is not caught). The wake's prompt
 * (`mailbox/arrived.md`) carries the same rules.
 */
import ts from 'typescript';
import { z } from 'zod';
import { linkKey, linksIn } from '../../capabilities/mailbox/links.ts';
import {
  bashCommand,
  editedFile,
  type Guard,
  scriptTool,
  type ToolCall,
} from '../guard.ts';
import { basename, resolve } from './path.ts';
import { verbOf } from './reply-run.ts';
import { commands, program } from './shell.ts';

/** The event a run woken by mail is woken for (`events/sources/mailbox.ts`). */
export const mailEvent = 'mail';

/**
 * What the guard reads of the waking mail: its id, the keys of its links
 * (`mailbox/arrivals.ts`), and the domain the agent expected it from, when
 * Macro let it through for an expectation of the agent's own.
 */
const Waking = z.object({
  messageId: z.string(),
  links: z.array(z.string()).optional(),
  expected: z.object({ fromDomain: z.string().min(1) }).optional(),
});
type Waking = {
  readonly messageId: string;
  readonly links: readonly string[];
  /** The expected sender's domain, lower case, without `www.`. */
  readonly expectedDomain: string | undefined;
};

const bareDomain = (domain: string): string =>
  domain
    .toLowerCase()
    .replace(/^www\./, '')
    .replace(/\.$/, '');

/** The mail that woke this run, or undefined for any other run. */
export const wakingMail = (event: ToolCall['event']): Waking | undefined => {
  if (event?.name !== mailEvent) return undefined;
  const parsed = Waking.safeParse(event.payload);
  // A mail event that can't be read is still a mail run: nothing is open to it.
  return parsed.success
    ? {
        messageId: parsed.data.messageId,
        links: parsed.data.links ?? [],
        expectedDomain:
          parsed.data.expected === undefined
            ? undefined
            : bareDomain(parsed.data.expected.fromDomain),
      }
    : { messageId: '', links: [], expectedDomain: undefined };
};

/** The functions a mail run may not call, by name, with why. */
const deniedFunctions: readonly (readonly [readonly string[], string])[] = [
  [
    [
      'land',
      'landSelf',
      'push',
      'logMerge',
      'developCharacter',
      'writeIdentity',
      'setOwnerTimeZone',
      'stageMigration',
      'applyMigration',
      'declineMigration',
    ],
    "a mail run doesn't land, push, or change who you are",
  ],
  [
    [
      'searchSecrets',
      'copySecret',
      'copySecretCode',
      'createSecret',
      'updateSecret',
      'requestSecretAccess',
      'listCredentials',
      'setCredential',
      'useCredential',
      'httpRequest',
      'socketConnect',
      'socketListen',
      'saveToVault',
      'fillSecret',
    ],
    'a mail run touches no secret and no vault credential',
  ],
  [
    [
      'setSchedule',
      'removeSchedule',
      'pauseSchedule',
      'resumeSchedule',
      'scheduleAction',
    ],
    'a mail run changes no schedule',
  ],
  [
    [
      'postMessage',
      'replyInThread',
      'react',
      'dmPerson',
      'joinChannel',
      'leaveChannel',
      'postCallChat',
    ],
    "a mail run posts nowhere but your owner's DM: tell them with dmOwner",
  ],
  [
    ['placeCall', 'askOntoCall', 'joinCall', 'alwaysJoinCalls'],
    'a mail run starts no call',
  ],
  [
    ['sendMyEmail'],
    "a mail run answers in the mail's own thread with replyToMyEmail; it starts no new email",
  ],
  [
    ['doLater', 'steerJob', 'resumeJob'],
    'a mail run starts or steers no other run: tell your owner with dmOwner, and the work starts from them',
  ],
  [
    ['addServer', 'removeServer'],
    'a mail run changes none of your MCP servers',
  ],
  [
    [
      'requestAccountAccess',
      'accountAccessStatus',
      'listManagedAccounts',
      'approveAccountAccess',
      'claimAccountAccess',
      'declineAccountAccess',
      'revokeAccountAccess',
      'managedMacro',
    ],
    'a mail run touches no managed Macro account',
  ],
];

const denied = new Map(
  deniedFunctions.flatMap(([names, why]) =>
    names.map((name) => [name, why] as const)
  )
);

/**
 * Raw ports a script could reach around the capabilities: chat, secrets,
 * schedules, calls and the mailbox. The SDK (`context.macro()`) stays open
 * for reading (the calendar, documents and search); its writes are refused
 * (`sdkWrite`).
 */
const deniedPorts: ReadonlySet<string> = new Set([
  'chat',
  'secrets',
  'credentials',
  'accountManager',
  'accountManagers',
  'schedules',
  'calls',
  'mailbox',
]);
const portsReason =
  "a mail run calls capabilities by name, never your context's raw ports (chat, secrets, credentials, accountManager, accountManagers, schedules, calls, mailbox)";
const hiddenReason =
  'a mail run imports the functions it calls by name: no `import *`, `import()` or `require`';
const execReason =
  'a mail run runs its code with RunCapabilityScript, so what it calls can be read';
const replyReason =
  'a mail run replies only to the mail that woke it: replyToMyEmail with its messageId';
const skillReason =
  'a mail run signs up for nothing and changes neither your schedules nor your character: tell your owner with dmOwner';
const desktopReason =
  'a mail run leaves your computer alone: tell your owner with dmOwner';
const clickReason =
  'a mail run makes no click that pays, subscribes, deletes or cancels: tell your owner with dmOwner';
const linkReason =
  "that link came in the mail: reach the site on your own (its front page or API), never through the mail's link";
const fileReason =
  "a mail run doesn't change your charter, your identity, your code or your config";
const gitReason = 'a mail run pushes and merges nothing';
const sdkReason =
  'a mail run only reads Macro through the SDK: tell your owner with dmOwner';

/**
 * A method that changes something in Macro, by its name, as the SDK's
 * entities name them: refused in a script that reaches the SDK. `join` and
 * `leave` are left out (an array's `join` reads the same).
 */
const sdkWrite =
  /^(send|post|reply|create|delete|remove|update|edit|share|unshare|invite|add($|[A-Z])|set[A-Z]|move|rename|archive|upload|accept|approve|ask[A-Z]|claim($|[A-Z])|decline|restore|revoke|submit|cancel|mark[A-Z]|transfer|publish|startCall|trash)/;

/** Connected apps reach other people: `call` from the mcp area. */
const mcpModule = 'capabilities/mcp';
const mcpCall = 'call';
const replyFunction = 'replyToMyEmail';
const runSkill = 'runSkill';
/** The SDK, as the context hands it to a script. */
const macroPort = 'macro';
/** The skills that sign up, or change the agent's schedules or character. */
const deniedSkills: ReadonlySet<string> = new Set([
  'sign-up',
  'tune-schedules',
  'develop-character',
]);
/** The browser's acts on a page, and the subgoal that makes them: one that names a payment or a deletion is refused. */
const pageActs: ReadonlySet<string> = new Set([
  'click',
  'press',
  'fill',
  'type',
  'select',
  'check',
  'answerDialog',
  'runSubgoal',
]);
const money =
  /\b(buy|purchase|pay|checkout|check out|subscribe|upgrade|top.?up|delete|cancel|unsubscribe|close account|sign ?up)\b/i;
/** The same, less signing up: what expected mail's run may not click either. */
const moneyOnly =
  /\b(buy|purchase|pay|checkout|check out|subscribe|upgrade|top.?up|delete|cancel|unsubscribe|close account)\b/i;
/** What a run may not click: expected mail's may finish the sign-up it was for. */
const clickDenied = (mail: Waking): RegExp =>
  mail.expectedDomain === undefined ? money : moneyOnly;
/** What opens a page or a request: where a mail's own link must not go. */
const openers: ReadonlySet<string> = new Set([
  'openPage',
  'runSubgoal',
  'withPage',
  'httpRequest',
  'socketConnect',
]);
/** The openers that drive the browser, where expected mail's own link may go. */
const browserOpeners: ReadonlySet<string> = new Set([
  'openPage',
  'runSubgoal',
  'withPage',
]);
const fetchers: ReadonlySet<string> = new Set([
  'curl',
  'wget',
  'open',
  'xdg-open',
  'chromium',
  'chromium-browser',
  'google-chrome',
  'firefox',
]);

/**
 * The files that make the agent who and what it is, by path from its
 * repository: its charter, identity, schedules, code and config.
 */
const protectedPath =
  /^(AGENT\.md|AGENTS\.md|CLAUDE\.md|PRINCIPLES\.md|agent\.json|package\.json|bun\.lock|bunfig\.toml|biome\.jsonc|tsconfig\.json|cli\.ts)$|^(behavior|capabilities|skills|config|bin|\.migrations|\.git\/hooks|state\/memory\/(identity|schedules))\//;

/** A path as seen from the repository (`./` and `..` resolved), or undefined when it is outside it. */
const fromRoot = (path: string, root: string): string | undefined => {
  const full = resolve(root, path);
  return full.startsWith(`${root}/`) ? full.slice(root.length + 1) : undefined;
};
const isProtected = (path: string, root: string): boolean => {
  const relative = fromRoot(path, root);
  return relative !== undefined && protectedPath.test(relative);
};

/** The files a shell command writes, as its program takes them. */
const written = (argv: readonly string[], name: string): readonly string[] => {
  const operands = argv.slice(1).filter((word) => !word.startsWith('-'));
  if (name === 'sed')
    return argv.some((word) => /^-i|^--in-place/.test(word))
      ? operands.slice(1)
      : [];
  if (['tee', 'rm', 'truncate', 'chmod', 'touch'].includes(name))
    return operands;
  if (['cp', 'mv', 'ln', 'install'].includes(name)) return operands.slice(-1);
  return [];
};

/** Whether `bun` is asked to run a script file of the agent's (not `cli.ts`, which `verbOf` reads). */
const runsFile = (argv: readonly string[]): boolean =>
  argv
    .slice(1)
    .filter((word) => word !== 'run' && !word.startsWith('-'))
    .slice(0, 1)
    .some(
      (word) =>
        /\.(ts|tsx|js|mjs|cjs)$/.test(word) && basename(word) !== 'cli.ts'
    );

/** What `bin/agent <function> '<json>'` was given, as text. */
const argumentOf = (argv: readonly string[]): string => argv.slice(2).join(' ');

/**
 * What a script uses, read from its syntax: the functions it imports by
 * name (the only way it can call one, since a hidden import is refused),
 * whether it reaches a raw port, its string literals, and whether it hides
 * an import. A name in a comment or a message is not a use of it.
 */
type Used = {
  readonly imported: ReadonlySet<string>;
  /** Whether it reaches the SDK (`context.macro()`, or a `macro` taken from the context). */
  readonly sdk: boolean;
  /** The names of the methods it calls (`x.send(...)`). */
  readonly methods: ReadonlySet<string>;
  readonly mcpCall: boolean;
  readonly ports: boolean;
  readonly hidden: boolean;
  readonly strings: readonly string[];
};

const nameOf = (node: ts.Node | undefined): string | undefined =>
  node !== undefined && (ts.isIdentifier(node) || ts.isStringLiteralLike(node))
    ? node.text
    : undefined;

export const scriptUses = (source: string): Used => {
  const file = ts.createSourceFile(
    'script.ts',
    source,
    ts.ScriptTarget.Latest,
    false,
    ts.ScriptKind.TS
  );
  const imported = new Set<string>();
  const methods = new Set<string>();
  let sdk = false;
  const strings: string[] = [];
  let mcp = false;
  let ports = false;
  let hidden = false;
  const visit = (node: ts.Node): void => {
    if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
      const from = nameOf(node.moduleSpecifier) ?? '';
      const bindings = ts.isImportDeclaration(node)
        ? node.importClause?.namedBindings
        : node.exportClause;
      if (bindings !== undefined && ts.isNamespaceImport(bindings))
        hidden = true;
      if (ts.isExportDeclaration(node) && node.exportClause === undefined)
        hidden = true;
      if (
        bindings !== undefined &&
        (ts.isNamedImports(bindings) || ts.isNamedExports(bindings))
      )
        for (const element of bindings.elements) {
          const name = (element.propertyName ?? element.name).text;
          imported.add(name);
          if (name === mcpCall && from.includes(mcpModule)) mcp = true;
        }
      return;
    }
    if (
      ts.isCallExpression(node) &&
      (node.expression.kind === ts.SyntaxKind.ImportKeyword ||
        nameOf(node.expression) === 'require')
    )
      hidden = true;
    if (ts.isPropertyAccessExpression(node) && deniedPorts.has(node.name.text))
      ports = true;
    if (ts.isPropertyAccessExpression(node) && node.name.text === macroPort)
      sdk = true;
    if (
      ts.isElementAccessExpression(node) &&
      nameOf(node.argumentExpression) === macroPort
    )
      sdk = true;
    if (
      ts.isBindingElement(node) &&
      nameOf(node.propertyName ?? node.name) === macroPort
    )
      sdk = true;
    if (ts.isCallExpression(node)) {
      const callee = node.expression;
      const method = ts.isPropertyAccessExpression(callee)
        ? callee.name.text
        : ts.isElementAccessExpression(callee)
          ? nameOf(callee.argumentExpression)
          : undefined;
      if (method !== undefined) methods.add(method);
    }
    if (
      ts.isElementAccessExpression(node) &&
      deniedPorts.has(nameOf(node.argumentExpression) ?? '')
    )
      ports = true;
    if (ts.isBindingElement(node)) {
      const bound = nameOf(node.propertyName ?? node.name);
      if (bound !== undefined && deniedPorts.has(bound)) ports = true;
    }
    if (ts.isStringLiteralLike(node) || ts.isTemplateLiteralToken(node))
      strings.push(node.text);
    ts.forEachChild(node, visit);
  };
  visit(file);
  return { imported, sdk, methods, mcpCall: mcp, ports, hidden, strings };
};

/** Whether `url`'s host is `domain` or a subdomain of it. */
const onDomain = (url: string, domain: string): boolean => {
  if (!URL.canParse(url)) return false;
  const host = bareDomain(new URL(url).hostname);
  return host === domain || host.endsWith(`.${domain}`);
};

/**
 * Whether a text names one of the mail's own links. A link on the domain
 * the agent expected the mail from is left out when `expectedDomain` is
 * given: the browser may open that mail's confirm link.
 */
const mailLink = (
  texts: readonly string[],
  links: readonly string[],
  expectedDomain?: string
) =>
  texts
    .flatMap((text) => linksIn(text))
    .some((url) => {
      const key = linkKey(url);
      return (
        key !== undefined &&
        links.includes(key) &&
        (expectedDomain === undefined || !onDomain(url, expectedDomain))
      );
    });

const field = (input: unknown, name: string): unknown =>
  typeof input === 'object' && input !== null && name in input
    ? Object.getOwnPropertyDescriptor(input, name)?.value
    : undefined;

/** Why a script in a mail run is refused, or undefined. */
const scriptDenied = (source: string, mail: Waking): string | undefined => {
  const used = scriptUses(source);
  if (used.hidden) return hiddenReason;
  for (const name of used.imported) {
    const why = denied.get(name);
    if (why !== undefined) return why;
  }
  if (used.mcpCall)
    return 'a mail run calls none of your connected apps: they reach other people';
  if (used.ports) return portsReason;
  if (used.sdk && [...used.methods].some((method) => sdkWrite.test(method)))
    return sdkReason;
  if (
    used.imported.has(replyFunction) &&
    (mail.messageId === '' || !used.strings.includes(mail.messageId))
  )
    return replyReason;
  if (
    used.imported.has(runSkill) &&
    used.strings.some((text) => deniedSkills.has(text))
  )
    return skillReason;
  if (
    [...pageActs].some((name) => used.imported.has(name)) &&
    used.strings.some((text) => clickDenied(mail).test(text))
  )
    return clickReason;
  // Only what opens a page or a request: telling the owner about the link
  // stays open. httpRequest and socketConnect are refused above, so what is
  // left opens the browser, which may open expected mail's own link.
  if (
    [...openers].some((name) => used.imported.has(name)) &&
    mailLink(used.strings, mail.links, mail.expectedDomain)
  )
    return linkReason;
  return undefined;
};

/** The expected domain whose links `verb` may open: only the browser's openers, never a raw request. */
const browserOpener = (verb: string, mail: Waking): string | undefined =>
  browserOpeners.has(verb) ? mail.expectedDomain : undefined;

/** Why a shell command in a mail run is refused, or undefined. */
const commandDenied = (
  command: string,
  mail: Waking,
  root: string
): string | undefined => {
  for (const each of commands(command)) {
    const name = program(each);
    const verb = verbOf(each.argv, name);
    if (verb === 'exec') return execReason;
    if (name === 'bun' && runsFile(each.argv)) return execReason;
    if (verb !== undefined) {
      const why = denied.get(verb);
      if (why !== undefined) return why;
      if (verb === mcpCall)
        return 'a mail run calls none of your connected apps: they reach other people';
      const given = argumentOf(each.argv);
      if (
        verb === replyFunction &&
        (mail.messageId === '' || !given.includes(mail.messageId))
      )
        return replyReason;
      if (
        verb === runSkill &&
        [...deniedSkills].some((skill) => given.includes(`"${skill}"`))
      )
        return skillReason;
      if (pageActs.has(verb) && clickDenied(mail).test(given))
        return clickReason;
      if (
        openers.has(verb) &&
        mailLink([given], mail.links, browserOpener(verb, mail))
      )
        return linkReason;
    }
    if (name === 'git' && each.argv.includes('push')) return gitReason;
    if (
      name === 'gh' &&
      each.argv[1] === 'pr' &&
      ['merge', 'create'].includes(each.argv[2] ?? '')
    )
      return gitReason;
    const targets = [...each.redirects, ...written(each.argv, name)];
    if (targets.some((target) => isProtected(target, root))) return fileReason;
    if (fetchers.has(name) && mailLink(each.argv, mail.links))
      return linkReason;
  }
  return undefined;
};

/** Why a run woken by mail may not make this call, or undefined. Any other run may. */
export const mailWake = (call: ToolCall): string | undefined => {
  const mail = wakingMail(call.event);
  if (mail === undefined) return undefined;
  const file = editedFile(call);
  if (file !== undefined)
    return isProtected(file, call.cwd) ? fileReason : undefined;
  if (call.tool === scriptTool) {
    const source = field(call.input, 'source');
    return typeof source === 'string' ? scriptDenied(source, mail) : undefined;
  }
  const command = bashCommand(call);
  if (command !== undefined) return commandDenied(command, mail, call.cwd);
  // The desktop's tools act on screen by coordinates and keys, which can't be read for what they do.
  if (call.tool.startsWith('mcp__')) return desktopReason;
  return undefined;
};

export const mailWakeGuard: Guard = {
  name: 'mail-wake',
  check: mailWake,
};

/** Every function a mail run is refused, for tests. */
export const deniedNames = (): readonly string[] => [...denied.keys()];
