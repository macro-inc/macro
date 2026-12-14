/**
 * The charter every wake and call is given, in layers. First the packaged
 * base (L0), headed "From Macro, who made you": the product's rules, ending
 * with a fixed line that they win any conflict. Then the repository's layer (L1), which shapes how the
 * teammate works inside those rules: its guiding principles
 * (`PRINCIPLES.md`), then its owner's standing instructions (`AGENT.md`).
 */
import accountManagerGuidance from '../capabilities/account-manager/guidance.md' with {
  type: 'text',
};
import browserGuidance from '../capabilities/browser/guidance.md' with {
  type: 'text',
};
import callsGuidance from '../capabilities/calls/guidance.md' with {
  type: 'text',
};
import captchaGuidance from '../capabilities/captcha/guidance.md' with {
  type: 'text',
};
import flowsGuidance from '../capabilities/flows/guidance.md' with {
  type: 'text',
};
import mailboxGuidance from '../capabilities/mailbox/guidance.md' with {
  type: 'text',
};
import mcpGuidance from '../capabilities/mcp/guidance.md' with { type: 'text' };
import secretsGuidance from '../capabilities/secrets/guidance.md' with {
  type: 'text',
};
import workLogGuidance from '../capabilities/work-log/guidance.md' with {
  type: 'text',
};
import baseWins from './charter/base-wins.md' with { type: 'text' };
import chips from './charter/chips.md' with { type: 'text' };
import intro from './charter/intro.md' with { type: 'text' };
import macro from './charter/macro.md' with { type: 'text' };
import memory from './charter/memory.md' with { type: 'text' };
import owner from './charter/owner.md' with { type: 'text' };
import running from './charter/running.md' with { type: 'text' };
import self from './charter/self.md' with { type: 'text' };
import source from './charter/source.md' with { type: 'text' };
import trust from './charter/trust.md' with { type: 'text' };
import who from './charter/who.md' with { type: 'text' };
import { fill } from './fill.ts';

const before = [
  intro,
  who,
  trust,
  memory,
  running,
  macro,
  // Chips and cards come from the SDK's typed helpers, never typed tags.
  `## Mentioning Macro items\n\n${chips}`,
  callsGuidance,
  browserGuidance,
  captchaGuidance,
  secretsGuidance,
  flowsGuidance,
  accountManagerGuidance,
  mailboxGuidance,
  mcpGuidance,
  workLogGuidance,
  self,
  source,
  owner,
  baseWins,
].map((section) => fill(section));

/** Where the owner's layer starts, as the base's own heading names Macro's. */
const fromOwner = '# From your owner';

/** Text from the repository, taken as written: it is never filled in. */
const asWritten = (text: string): readonly string[] => {
  const written = text.replace(/\n$/, '');
  return written.trim() === '' ? [] : [written];
};

/**
 * The charter: the base, then the teammate's guiding principles, then its
 * owner's standing instructions (`AGENT.md`'s text).
 */
export const charter = ({
  principles,
  standing,
}: {
  readonly principles: string;
  readonly standing: string;
}): string =>
  [
    ...before,
    ...asWritten(principles),
    ...asWritten(standing).map((text) => `${fromOwner}\n\n${text}`),
  ].join('\n\n');
