import type { Script as ScriptOf } from '../../../../core/code.ts';

export type Context = { readonly greeting: string };

/** What a script of this pretend agent is given. */
export type Script = ScriptOf<Context>;

/** Greets someone by name. */
export const greet = async (
  { greeting }: Context,
  name: string,
  punctuation: string = '!'
): Promise<string> => `${greeting}, ${name}${punctuation}`;

export const shout = (context: Context, { name }: { readonly name: string }) =>
  greet(context, name.toUpperCase());

/** How many greetings there are. */
export const greetings = 1;

const defaults = { name: 'muppet', times: 1 };

/** Greets the default someone, unless told otherwise. */
export const greetDefault = (
  context: Context,
  input: Partial<typeof defaults> = {}
) => greet(context, { ...defaults, ...input }.name);

const sent = (status: 'posted' | 'failed') => ({ status });

/** Whether a greeting got through: an alias derived from a value. */
export type Sent = ReturnType<typeof sent>;

/** Sends a greeting, saying whether it got through. */
export const send = async (
  context: Context,
  name: string
): Promise<{ readonly delivery: Sent['status'] }> => ({
  delivery: (await greet(context, name)) === '' ? 'failed' : 'posted',
});

/** Greets again unless the last one got through. */
export const resend = (
  context: Context,
  { delivery }: { readonly delivery: Sent['status'] }
) => (delivery === 'posted' ? Promise.resolve('') : greet(context, 'again'));
