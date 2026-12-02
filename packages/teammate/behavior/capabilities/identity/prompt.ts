/**
 * What the agent is told about itself on every wake. Until it has written
 * down what its owner has told it, the name in agent.json is what it knows.
 */
import { fill } from '../../prompt/fill.ts';
import introduceText from './introduce.md' with { type: 'text' };
import introduceFallbackText from './introduce-fallback.md' with {
  type: 'text',
};
import introduceFallbackNamed from './introduce-fallback-named.md' with {
  type: 'text',
};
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

/** What the agent is asked on the first wake of its life. */
export const introduce = fill(introduceText);

/**
 * The first hello the owner is sent with no model, when every first wake
 * ended without one.
 */
export const introduceFallback = (name: string | undefined): string =>
  name === undefined
    ? fill(introduceFallbackText)
    : fill(introduceFallbackNamed, { name });
