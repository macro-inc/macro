/**
 * The rules for storing a credential and for handing one to a program. A
 * value is made here or read from a program's output, checked, and stored;
 * it never passes through a model, and nothing here gives one back.
 */

/** Shortest value that will be stored; a generated password is `passwordLength` characters. */
export const minimumLength = 16;

export const passwordLength = 24;

/**
 * What a generated password is made of: upper and lower case letters,
 * digits and symbols, without look-alikes (I, l, O, o, 0, 1). It holds at
 * least one of each, which is what sites' password rules ask for.
 */
export const passwordCharacters = [
  'ABCDEFGHJKLMNPQRSTUVWXYZ',
  'abcdefghijkmnpqrstuvwxyz',
  '23456789',
  '!#%*+-=_',
] as const;

const alphabet = passwordCharacters.join('');

/** Bytes from here up are dropped, so that each character is equally likely. */
const unbiasedBelow = 256 - (256 % alphabet.length);

/** Where randomness comes from, injected. */
export type Random = {
  readonly bytes: (count: number) => Uint8Array;
};

/**
 * A strong password, the only generator: every password the agent makes
 * (a credential, a vault login) comes from here, never from a model or a
 * page. Each character is drawn uniformly (bytes that would favour the
 * alphabet's start are dropped), and a draw missing a kind of character is
 * drawn again whole, so every password with all four is equally likely.
 */
export const newPassword = (random: Pick<Random, 'bytes'>): string => {
  for (;;) {
    let password = '';
    while (password.length < passwordLength)
      for (const byte of random.bytes(passwordLength - password.length))
        if (byte < unbiasedBelow) password += alphabet[byte % alphabet.length];

    const hasEveryKind = passwordCharacters.every((characters) =>
      [...password].some((character) => characters.includes(character))
    );
    if (hasEveryKind) return password;
  }
};

/** A credential's name is an environment variable's: it is often handed to a program as one. */
export const checkName = (name: string): void => {
  if (!/^[A-Z][A-Z0-9_]*$/.test(name))
    throw new Error(
      `refusing ${JSON.stringify(name)}: a name is upper case letters, digits and underscores, e.g. EXAMPLE_API_KEY`
    );
};

/**
 * The value to store under `name`, or a throw. A command that fails halfway
 * through a pipe can print nothing and still exit 0, so an empty or short
 * value is refused, and nothing is stored.
 */
export const checkSecret = (name: string, value: string): string => {
  checkName(name);
  const trimmed = value.replace(/\r?\n$/, '');
  if (/\s/.test(trimmed))
    throw new Error(`refusing ${name}: the value has whitespace in it`);
  if (trimmed.length < minimumLength)
    throw new Error(
      `refusing ${name}: ${trimmed.length > 0 ? 'shorter than' : 'empty, not even'} ${minimumLength} characters; nothing stored`
    );
  return trimmed;
};

/** What a program printed, when it is to be stored: a program that prints a string as JSON means the string inside. */
export const printedValue = (stdout: string): string => {
  const text = stdout.trim();
  if (!text.startsWith('"')) return text;
  try {
    const parsed: unknown = JSON.parse(text);
    return typeof parsed === 'string' ? parsed : text;
  } catch {
    return text;
  }
};

const redacted = '[redacted]';

/** `text` with every one of `secrets` cut out, so a program that echoes what it was given doesn't hand it to the model. */
export const redact = (text: string, secrets: readonly string[]): string =>
  secrets
    .filter((secret) => secret !== '')
    .reduce((clean, secret) => clean.replaceAll(secret, redacted), text);
