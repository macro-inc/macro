/**
 * What the agent is told about itself on every wake. Until it has written
 * down what its owner has told it, the name in agent.json is what it knows.
 */
import type { Module } from '@macro-inc/muppet/core/capability';
import type { Exported } from '@macro-inc/muppet/core/code';
import { scriptStart } from '@macro-inc/muppet/runtimes/pieces';
import { fill } from '../../prompt/fill.ts';
import introduceText from './introduce.md' with { type: 'text' };
import introduceFallbackText from './introduce-fallback.md' with {
  type: 'text',
};
import introduceFallbackKnownText from './introduce-fallback-known.md' with {
  type: 'text',
};
import introduceFallbackKnownNamed from './introduce-fallback-known-named.md' with {
  type: 'text',
};
import introduceFallbackNamed from './introduce-fallback-named.md' with {
  type: 'text',
};
import introduceKnownText from './introduce-known.md' with { type: 'text' };
import introduceSend from './introduce-send.md' with { type: 'text' };
import knownText from './known.md' with { type: 'text' };
import nameQuestion from './name-question.md' with { type: 'text' };
import named from './named.md' with { type: 'text' };
import unknownText from './unknown.md' with { type: 'text' };
import unnamed from './unnamed.md' with { type: 'text' };

/** The configured name, or none when it is blank. */
export const givenName = (name: string): string | undefined => {
  const trimmed = name.trim();
  return trimmed === '' ? undefined : trimmed;
};

/** Added to every wake until the agent has written who it is. */
export const unknown = (name: string | undefined): string =>
  fill(unknownText, {
    nameContext:
      name === undefined
        ? fill(unnamed)
        : fill(named, { name: JSON.stringify(name) }),
    nameQuestion: name === undefined ? `${fill(nameQuestion)}\n` : '',
  });

/** Added to every wake once the agent has written who it is. */
export const known = (identity: string): string =>
  fill(knownText, { identity });

/** What the hello's script is written against: the agent's `Script` type, and the chat module, which has `dmOwner`. */
export type HelloScript = {
  readonly script: Exported;
  readonly chat: Pick<Module, 'file'>;
};

/**
 * Where an agent's repository finds the hello's imports: package paths,
 * not this checkout's files, since the request is stored in its schedule
 * and must still resolve after the runtime under it changes.
 */
export const packagedHello: HelloScript = {
  script: { file: '@macro-inc/teammate/behavior/index.ts', name: 'Script' },
  chat: { file: '@macro-inc/teammate/capabilities/chat' },
};

/** What the agent replaces with its words; left in, the script doesn't type-check, so it never posts. */
export const helloPlaceholder = 'HELLO';

/**
 * The script that DMs the owner the hello, ready to run but for its words:
 * the first wake needs no round trip to look up how. It starts as every
 * script does (`scriptStart`); a test type-checks it, filled in, against
 * the real `dmOwner`.
 */
export const helloScript = ({ script, chat }: HelloScript): string =>
  [
    `import { dmOwner } from ${JSON.stringify(chat.file)};`,
    scriptStart(script),
    `  return dmOwner(context, { text: ${helloPlaceholder} });`,
    '}',
  ].join('\n');

/** A string literal a model would write: quoted, or a template with no substitution. */
const stringLiteral =
  /^(?:"(?:[^"\\\n\r]|\\.)*"|'(?:[^'\\\n\r]|\\.)*'|`(?:[^`\\$]|\\.|\$(?!\{))*`)$/s;

/**
 * Whether `source` is the hello's script (`helloScript`) with its
 * placeholder replaced by one string literal and nothing else: a script
 * whose type-check is already done (a test checks it), so the first wake's
 * hello never waits on a cold checker.
 */
export const isHelloScript = (
  source: string,
  hello: HelloScript = packagedHello
): boolean => {
  const [before, after, ...more] = helloScript(hello).split(helloPlaceholder);
  if (before === undefined || after === undefined || more.length > 0)
    return false;
  const trimmed = source.trim();
  if (!trimmed.startsWith(before) || !trimmed.endsWith(after.trimEnd()))
    return false;
  const words = trimmed
    .slice(before.length, trimmed.length - after.trimEnd().length)
    .trim();
  return stringLiteral.test(words);
};

/**
 * What the agent is asked on the first wake of its life: to say hello, and,
 * when its owner described it when they invited it (`described`), to say it in
 * the words of that description instead of saying it doesn't know yet. It
 * carries the script that sends it (`helloScript`).
 */
export const introduce = (described: boolean, hello: HelloScript): string =>
  fill(described ? introduceKnownText : introduceText, {
    send: fill(introduceSend, { script: helloScript(hello) }),
  });

/**
 * The first hello the owner is sent with no model, when every first wake
 * ended without one.
 */
export const introduceFallback = (
  name: string | undefined,
  described: boolean
): string => {
  if (described)
    return name === undefined
      ? fill(introduceFallbackKnownText)
      : fill(introduceFallbackKnownNamed, { name });
  return name === undefined
    ? fill(introduceFallbackText)
    : fill(introduceFallbackNamed, { name });
};
