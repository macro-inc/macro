type Environment = Readonly<Record<string, string | undefined>>;

/**
 * What every child process gets from the agent's own environment: enough to
 * find programs, a home, a locale and a screen (its browser's DevTools
 * included, and its desktop's session bus and accessibility settings, so an
 * app a child opens on the screen shows the desktop tools its AT-SPI tree),
 * Bun's transpiler cache, and nothing else. The rest of
 * its environment (where its credentials are, anything a launcher left) stays
 * with it; a child is given more only by name, by whoever starts it.
 */
export const baseline = [
  'PATH',
  'HOME',
  'LANG',
  'TZ',
  'DISPLAY',
  'PULSE_SERVER',
  'XDG_RUNTIME_DIR',
  'DBUS_SESSION_BUS_ADDRESS',
  'GSETTINGS_SCHEMA_DIR',
  'ACCESSIBILITY_ENABLED',
  'MUPPET_BROWSER_CDP_URL',
  // The runtime's prebuilt, read-only transpiled code (`start-agent`): a
  // capability script's process loads the runtime from it instead of
  // transpiling it again.
  'BUN_RUNTIME_TRANSPILER_CACHE_PATH',
] as const;

/** A child's environment: the baseline of `own`, then `added`, where an undefined value unsets one. */
export const childEnvironment = (
  own: Environment,
  added: Environment = {}
): Record<string, string> =>
  Object.fromEntries(
    Object.entries({
      ...Object.fromEntries(baseline.map((name) => [name, own[name]])),
      ...added,
    }).flatMap(([name, value]) => (value === undefined ? [] : [[name, value]]))
  );

/** Where the Macro Anthropic gateway is, and its token (the agent's Macro key), from enrollment: only the relay uses them. */
export const anthropicKeys = [
  'ANTHROPIC_BASE_URL',
  'ANTHROPIC_AUTH_TOKEN',
] as const;

/**
 * The Anthropic gateway the relay forwards `/anthropic` to. Every Anthropic
 * model a teammate uses goes through it; enrollment that names none is an
 * error, not a mode.
 */
export const anthropicUpstream = (
  credentials: Readonly<Record<string, string>>
): { readonly url: string; readonly token: string } => {
  const url = credentials.ANTHROPIC_BASE_URL;
  const token = credentials.ANTHROPIC_AUTH_TOKEN;
  if (url === undefined || url === '' || token === undefined || token === '')
    throw new Error(
      `anthropic_gateway_missing: the credentials name no ${anthropicKeys.join(' and ')}`
    );
  return { url, token };
};

/** The relay's path to the Anthropic gateway. */
export const anthropicRoute = 'anthropic';
