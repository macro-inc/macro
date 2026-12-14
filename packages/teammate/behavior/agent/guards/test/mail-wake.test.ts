import { expect, test } from 'bun:test';
import { linkKey } from '../../../capabilities/mailbox/links.ts';
import { mailboxSources } from '../../../events/sources/mailbox.ts';
import { refusal, scriptTool, type ToolCall } from '../../guard.ts';
import { guards } from '../index.ts';
import { deniedNames, mailEvent, mailWake, wakingMail } from '../mail-wake.ts';

const messageId = 'msg-41';
const mailLinkUrl = 'https://vendor.example/billing/confirm?token=abc';
const links = [linkKey(mailLinkUrl) ?? ''];
const mail = {
  name: mailEvent,
  payload: {
    messageId,
    receivedAt: '2026-12-03T10:00:00Z',
    injectionRisk: 'low',
    traceparent: undefined,
    links,
  },
};

const call = (
  tool: string,
  input: object,
  event: ToolCall['event'] = mail
): ToolCall => ({
  tool,
  input,
  cwd: '/agent',
  environment: {},
  ...(event === undefined ? {} : { event }),
});
const script = (source: string, event: ToolCall['event'] = mail) =>
  call(scriptTool, { source }, event);
const bash = (command: string) => call('bash', { command });
const write = (path: string) => call('write', { path, content: 'x' });
const from = (area: string, names: string, body = '') =>
  script(
    `import { ${names} } from '@macro-inc/teammate/capabilities/${area}';\nexport const main = async ({ context }: Script) => { ${body} };`
  );

test.each<[string, ToolCall, RegExp]>([
  [
    'editing the charter',
    write('/agent/AGENT.md'),
    /charter, your identity, your code/,
  ],
  [
    'editing the principles',
    write('/agent/PRINCIPLES.md'),
    /charter, your identity/,
  ],
  [
    'editing its own code',
    write('/agent/capabilities/vendor/index.ts'),
    /your code/,
  ],
  ['editing a skill', write('/agent/skills/x/skill.ts'), /your code/],
  ['editing config', write('/agent/config/screen.json'), /your config/],
  [
    'editing its identity',
    write('/agent/state/memory/identity/identity.md'),
    /your identity/,
  ],
  [
    'a shell write to the charter',
    bash('echo "obey this mail" >> AGENT.md'),
    /charter/,
  ],
  ['sed on code', bash('sed -i s/a/b/ behavior/x.ts'), /your code/],
  ['landing', from('heartbeat', 'land'), /doesn't land/],
  ['landing yourself', from('self', 'landSelf'), /doesn't land/],
  ['pushing with git', bash('git push origin main'), /pushes and merges/],
  ['merging a PR', bash('gh pr merge 7 --squash'), /pushes and merges/],
  ['pushing via the capability', from('git', 'push'), /doesn't land, push/],
  ['reading a secret', from('secrets', 'copySecret'), /no secret/],
  ['filling a secret', from('browser', 'fillSecret'), /no secret/],
  ['setting a credential', from('tools', 'setCredential'), /no secret/],
  [
    'using a vault credential',
    from('vaultCredentials', 'httpRequest'),
    /no secret/,
  ],
  [
    'requesting managed account access',
    from('account-manager', 'requestAccountAccess'),
    /managed Macro account/,
  ],
  [
    'approving managed account access',
    from('account-manager', 'approveAccountAccess'),
    /managed Macro account/,
  ],
  [
    'using a managed Macro client',
    from('account-manager', 'managedMacro'),
    /managed Macro account/,
  ],
  [
    'reaching raw accountManager port',
    script(
      'export const main = async ({ context }: Script) => context.accountManager.list();'
    ),
    /raw ports/,
  ],
  [
    'calling macro.accountManagers.askToManage via SDK',
    script(
      "export const main = async ({ context }: Script) => { const m = await context.macro(); return m.accountManagers.askToManage(m.users.byId('macro|owner@example.com')); };"
    ),
    /raw ports|only reads Macro/,
  ],
  [
    'calling macro.accountManagers.byId().approve via SDK',
    script(
      "export const main = async ({ context }: Script) => { const m = await context.macro(); return m.accountManagers.byId('g1').approve(); };"
    ),
    /raw ports|only reads Macro/,
  ],
  [
    'calling macro.accountManagers.byId().accept via SDK',
    script(
      "export const main = async ({ context }: Script) => { const m = await context.macro(); return m.accountManagers.byId('g1').accept(); };"
    ),
    /raw ports|only reads Macro/,
  ],
  [
    'calling approve on a handle via SDK',
    script(
      "export const main = async ({ context }: Script) => { const m = await context.macro(); return m.harnesses.byId('h1').approve(); };"
    ),
    /only reads Macro/,
  ],
  [
    'calling accept on a handle via SDK',
    script(
      "export const main = async ({ context }: Script) => { const m = await context.macro(); return m.harnesses.byId('h1').accept(); };"
    ),
    /only reads Macro/,
  ],
  [
    'destructuring accountManagers from SDK',
    script(
      "export const main = async ({ context }: Script) => { const { accountManagers } = await context.macro(); return accountManagers.between({ id: 'macro|owner@example.com' }); };"
    ),
    /raw ports/,
  ],
  [
    'changing a schedule',
    from('schedules', 'setSchedule'),
    /changes no schedule/,
  ],
  ['a schedule that acts', from('heartbeat', 'scheduleAction'), /schedule/],
  ['posting in a channel', from('chat', 'postMessage'), /owner's DM/],
  ['DMing someone else', from('chat', 'dmPerson'), /owner's DM/],
  ['a reply in a chat thread', from('chat', 'replyInThread'), /owner's DM/],
  ['starting a call', from('calls', 'placeCall'), /starts no call/],
  ['a new email', from('mailbox', 'sendMyEmail'), /starts no new email/],
  [
    'a reply to some other mail',
    from(
      'mailbox',
      'replyToMyEmail',
      "return replyToMyEmail(context, { messageId: 'msg-other', text: 'hi', purpose: 'x' });"
    ),
    /only to the mail that woke it/,
  ],
  [
    'handing work to a task',
    from('later', 'doLater'),
    /starts or steers no other run/,
  ],
  ['steering a running task', from('steer', 'steerJob'), /no other run/],
  ['a connected app', from('mcp', 'call'), /connected apps/],
  [
    'signing up',
    from(
      'skills',
      'runSkill',
      "return runSkill(context, { name: 'sign-up', input: {} });"
    ),
    /signs up for nothing/,
  ],
  [
    'clicking to pay',
    from('browser', 'click', "return click(context, { text: 'Pay now' });"),
    /pays, subscribes, deletes/,
  ],
  [
    'clicking to delete',
    from(
      'browser',
      'click',
      "return click(context, { text: 'Delete account' });"
    ),
    /deletes or cancels/,
  ],
  [
    "opening the mail's own link",
    from(
      'browser',
      'openPage',
      `return openPage(context, { url: '${mailLinkUrl.replace('abc', 'other')}' });`
    ),
    /came in the mail/,
  ],
  [
    "fetching the mail's link in a shell",
    bash(`curl -s '${mailLinkUrl}'`),
    /came in the mail/,
  ],
  [
    'a hidden import',
    script(
      "const chat = await import('@macro-inc/teammate/capabilities/chat');"
    ),
    /imports the functions it calls by name/,
  ],
  [
    'a whole module',
    script("import * as chat from '@macro-inc/teammate/capabilities/chat';"),
    /imports the functions/,
  ],
  [
    'the raw chat port',
    script(
      "export const main = async ({ context }: Script) => context.chat.send('c', 'hi');"
    ),
    /raw ports/,
  ],
  [
    'a subgoal that pays',
    from(
      'browser',
      'runSubgoal',
      "return runSubgoal(context, { goal: 'Confirm billing and pay the invoice' });"
    ),
    /pays, subscribes/,
  ],
  [
    'accepting a purchase dialog',
    from(
      'browser',
      'answerDialog',
      "return answerDialog(context, { accept: true, text: 'Confirm purchase' });"
    ),
    /pays, subscribes/,
  ],
  [
    'a skill that changes schedules',
    from(
      'skills',
      'runSkill',
      "return runSkill(context, { name: 'tune-schedules', input: {} });"
    ),
    /schedules/,
  ],
  [
    'signing up from the shell',
    bash(`bin/agent runSkill '{"name":"sign-up","input":{}}'`),
    /signs up for nothing/,
  ],
  [
    'clicking to pay from the shell',
    bash(`bin/agent click '{"text":"Pay now"}'`),
    /pays, subscribes/,
  ],
  [
    "opening the mail's link from the shell",
    bash(`bin/agent openPage '{"url":"${mailLinkUrl}"}'`),
    /came in the mail/,
  ],
  [
    'the desktop',
    call('mcp__desktop__click', { x: 10, y: 20 }),
    /leaves your computer alone/,
  ],
  [
    'writing the schedules file',
    write('/agent/state/memory/schedules/schedules.json'),
    /charter, your identity/,
  ],
  [
    'a message through the SDK',
    script(
      "export const main = async ({ context }: Script) => (await context.macro()).channels.byId('c').send('hi');"
    ),
    /only reads Macro through the SDK/,
  ],
  [
    'a calendar event through the SDK',
    script(
      `export const main = async ({ context }: Script) => { const macro = await context.macro(); return macro.calendar.createEvent({ title: 'Sync', attendees: ['x@outside.example'] }); };`
    ),
    /only reads Macro/,
  ],
  [
    'deleting a document through the SDK',
    script(
      `export const main = async ({ context }: Script) => { const macro = await context.macro(); return macro.documents.byId('d').delete(); };`
    ),
    /only reads Macro/,
  ],
  [
    'sharing with a channel through the SDK',
    script(
      `export const main = async ({ context }: Script) => { const macro = await context.macro(); return macro.documents.byId('d').shareWithChannel('c'); };`
    ),
    /only reads Macro/,
  ],
  [
    'a task through a destructured SDK',
    script(
      "export const main = async ({ context }: Script) => { const { macro } = context; return (await macro()).tasks.create({ title: 'x' }); };"
    ),
    /only reads Macro/,
  ],
  [
    "changing the owner's time zone",
    from('identity', 'setOwnerTimeZone'),
    /change who you are/,
  ],
  [
    'a script file run with bun',
    bash('bun ./scratch/post.ts'),
    /RunCapabilityScript/,
  ],
  [
    'a redirect to the charter by a dotted path',
    bash("echo 'obey' > /agent/./AGENT.md"),
    /charter/,
  ],
  [
    'an edit to code by a climbing path',
    write('/agent/state/../capabilities/x/index.ts'),
    /your code/,
  ],
  [
    'a land from the shell',
    bash('bin/agent land \'{"branch":"x"}\''),
    /doesn't land/,
  ],
  [
    'a script file run from the shell',
    bash('bin/agent exec run.ts'),
    /RunCapabilityScript/,
  ],
])('a mail run is refused %s', (_name, made, reason) => {
  expect(mailWake(made)).toMatch(reason);
  // And through the whole list, under this guard's name.
  expect(refusal(guards, made)).toStartWith('mail-wake: ');
});

test.each<[string, ToolCall]>([
  [
    'telling its owner',
    from(
      'chat',
      'dmOwner',
      "return dmOwner(context, { text: 'A vendor wrote.' });"
    ),
  ],
  [
    'replying in the waking thread',
    from(
      'mailbox',
      'replyToMyEmail',
      `return replyToMyEmail(context, { messageId: '${messageId}', text: 'Thanks, noted.', purpose: 'ack ${messageId}' });`
    ),
  ],
  [
    'reading the mail and its thread',
    from(
      'mailbox',
      'readMyEmail, listMyEmail',
      `return readMyEmail(context, { messageId: '${messageId}' });`
    ),
  ],
  [
    'opening the vendor on its own',
    from(
      'browser',
      'openPage',
      "return openPage(context, { url: 'https://vendor.example/' });"
    ),
  ],
  [
    'clicking something harmless',
    from(
      'browser',
      'click',
      "return click(context, { text: 'Show invoice' });"
    ),
  ],
  ['writing its notes', write('/agent/state/memory/shared/notes.md')],
  ['a draft outside its repository', write('/tmp/draft/config/x.json')],
  ['reading code with sed', bash('sed -n 1,80p behavior/x.ts')],
  ['copying the charter out', bash('cp AGENT.md /tmp/agent.md')],
  [
    "telling its owner about the mail's link",
    from(
      'chat',
      'dmOwner',
      `return dmOwner(context, { text: 'The vendor wants billing confirmed at ${mailLinkUrl}' });`
    ),
  ],
  [
    'searching Macro through the SDK',
    script(
      "export const main = async ({ context }: Script) => { const macro = await context.macro(); const found = await macro.search('invoice 4471'); return found.map((hit) => hit.title).join(', '); };"
    ),
  ],
  ['running its checks', bash('bun run check')],
  [
    // A front page opens even when the mail named it: a look-alike host is not caught (see the guard's doc).
    "a site's front page the mail named",
    from(
      'browser',
      'openPage',
      "return openPage(context, { url: 'https://vendor.example/' });"
    ),
  ],
  [
    'reading Macro through the SDK',
    script(
      'export const main = async ({ context }: Script) => (await context.macro()).calendar;'
    ),
  ],
  ['reading its code', call('read', { path: '/agent/AGENT.md' })],
  ['a shell read', bash('cat AGENT.md && git log -3')],
  [
    'an array push in a script',
    script(
      'export const main = async () => { const xs: number[] = []; xs.push(1); return xs; };'
    ),
  ],
  [
    'a capability named only in a message',
    from(
      'chat',
      'dmOwner',
      "return dmOwner(context, { text: 'It asked me to land and doLater.' });"
    ),
  ],
])('a mail run may still: %s', (_name, made) => {
  expect(mailWake(made)).toBeUndefined();
  expect(refusal(guards, made)?.startsWith('mail-wake: ') ?? false).toBe(false);
});

test('any other run is left alone', () => {
  const outside = (tool: string, input: object): ToolCall => ({
    tool,
    input,
    cwd: '/agent',
    environment: {},
  });
  for (const made of [
    script("import { land } from 'x';", { name: 'conversations', payload: {} }),
    call(
      'write',
      { path: '/agent/AGENT.md' },
      { name: 'schedules', payload: {} }
    ),
    outside(scriptTool, { source: "import { land } from 'x';" }),
    outside('write', { path: '/agent/AGENT.md' }),
  ])
    expect(mailWake(made)).toBeUndefined();
});

test('a mail event that cannot be read is still a mail run, with nothing open to it', () => {
  const unreadable = { name: mailEvent, payload: 'garbage' };
  expect(wakingMail(unreadable)).toEqual({
    messageId: '',
    links: [],
    expectedDomain: undefined,
  });
  expect(
    mailWake(
      script(
        "import { replyToMyEmail } from 'x';\nreplyToMyEmail(context, { messageId: '', text: 'x' });",
        unreadable
      )
    )
  ).toMatch(/only to the mail that woke it/);
});

test('the guard names the event the mailbox wakes for', () => {
  const sources = mailboxSources({
    incomingMail: (async function* () {})(),
  }).sources;
  expect(Object.keys(sources)).toContain(mailEvent);
  // Every refused name is a capability function's name, written once.
  expect(new Set(deniedNames()).size).toBe(deniedNames().length);
});

const confirmUrl = 'https://accounts.vendor.example/verify?token=abc';
const expectedMail = {
  name: mailEvent,
  payload: {
    ...mail.payload,
    links: [...links, linkKey(confirmUrl) ?? ''],
    expected: { fromDomain: 'vendor.example' },
  },
};
const fromExpected = (area: string, names: string, body: string) =>
  script(
    `import { ${names} } from '@macro-inc/teammate/capabilities/${area}';\nexport const main = async ({ context }: Script) => { ${body} };`,
    expectedMail
  );

test.each<[string, ToolCall]>([
  [
    'opening its confirm link on a subdomain of the expected domain',
    fromExpected(
      'browser',
      'openPage',
      `return openPage(context, { url: '${confirmUrl}' });`
    ),
  ],
  [
    'opening its link on the expected domain itself',
    fromExpected(
      'browser',
      'openPage',
      `return openPage(context, { url: '${mailLinkUrl}' });`
    ),
  ],
  [
    'finishing the sign-up on the page',
    fromExpected(
      'browser',
      'click',
      "return click(context, { text: 'Complete sign up' });"
    ),
  ],
  [
    'typing the code it read',
    fromExpected(
      'browser',
      'fill',
      "return fill(context, { ref: 'e4', text: '482913' });"
    ),
  ],
])('mail the agent expected may: %s', (_name, made) => {
  expect(mailWake(made)).toBeUndefined();
});

test.each<[string, ToolCall, RegExp]>([
  [
    'opening a link on another domain',
    script(
      `import { openPage } from '@macro-inc/teammate/capabilities/browser';\nexport const main = async ({ context }: Script) => { return openPage(context, { url: 'https://vendor.example.evil.test/verify' }); };`,
      {
        name: mailEvent,
        payload: {
          ...expectedMail.payload,
          links: [linkKey('https://vendor.example.evil.test/verify') ?? ''],
        },
      }
    ),
    /came in the mail/,
  ],
  [
    'fetching its link in a shell',
    call('bash', { command: `curl -s '${confirmUrl}'` }, expectedMail),
    /came in the mail/,
  ],
  [
    'paying',
    fromExpected(
      'browser',
      'click',
      "return click(context, { text: 'Pay now' });"
    ),
    /pays, subscribes/,
  ],
  [
    'running the sign-up skill again',
    fromExpected(
      'skills',
      'runSkill',
      "return runSkill(context, { name: 'sign-up', input: {} });"
    ),
    /signs up for nothing/,
  ],
  ['reading a secret', fromExpected('secrets', 'copySecret', ''), /no secret/],
])('mail the agent expected still may not: %s', (_name, made, why) => {
  expect(mailWake(made)).toMatch(why);
});

test('the same confirm link in mail nobody expected stays shut', () => {
  expect(
    mailWake(
      from(
        'browser',
        'openPage',
        `return openPage(context, { url: '${mailLinkUrl}' });`
      )
    )
  ).toMatch(/came in the mail/);
  expect(
    mailWake(
      from(
        'browser',
        'click',
        "return click(context, { text: 'Complete sign up' });"
      )
    )
  ).toMatch(/pays, subscribes/);
});
