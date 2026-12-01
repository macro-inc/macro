/**
 * The charter every wake and call is given: the product's sections, with
 * the owner's standing instructions (the repository's `AGENT.md`) in their
 * place among them.
 */
import browserGuidance from '../capabilities/browser/guidance.md' with {
  type: 'text',
};
import callsGuidance from '../capabilities/calls/guidance.md' with {
  type: 'text',
};
import captchaGuidance from '../capabilities/captcha/guidance.md' with {
  type: 'text',
};
import mailboxGuidance from '../capabilities/mailbox/guidance.md' with {
  type: 'text',
};
import secretsGuidance from '../capabilities/secrets/guidance.md' with {
  type: 'text',
};
import workersGuidance from '../capabilities/workers/guidance.md' with {
  type: 'text',
};
import intro from './charter/intro.md' with { type: 'text' };
import macro from './charter/macro.md' with { type: 'text' };
import memory from './charter/memory.md' with { type: 'text' };
import owner from './charter/owner.md' with { type: 'text' };
import running from './charter/running.md' with { type: 'text' };
import self from './charter/self.md' with { type: 'text' };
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
  callsGuidance,
  browserGuidance,
  captchaGuidance,
  secretsGuidance,
  mailboxGuidance,
  workersGuidance,
  self,
].map((section) => fill(section));

const after = [owner].map((section) => fill(section));

/**
 * The charter, around the owner's standing instructions (`AGENT.md`'s text,
 * taken as written: it is never filled in).
 */
export const charter = (standing: string): string => {
  const written = standing.replace(/\n$/, '');
  return [
    ...before,
    ...(written.trim() === '' ? [] : [written]),
    ...after,
  ].join('\n\n');
};
