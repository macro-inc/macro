type Environment = Readonly<Record<string, string | undefined>>;

/**
 * Where native addons that link `libstdc++` (sharp's libvips on NixOS) find it
 * when run in a dedicated child process. Kept out of `LD_LIBRARY_PATH` on
 * normal children (capability scripts, tool hosts, call brains) because setting
 * `LD_LIBRARY_PATH` globally breaks Nix Chromium and ffmpeg.
 */
export const nativeLibraryPathVariable = 'MUPPET_NATIVE_LIBRARY_PATH';

/** The library path for native addons that link `libstdc++`, from `LD_LIBRARY_PATH` or the forwarded variable. */
export const nativeLibraryPath = (own: Environment): string | undefined => {
  const value = own.LD_LIBRARY_PATH || own[nativeLibraryPathVariable];
  return value === undefined || value === '' ? undefined : value;
};

/**
 * What every child process gets from the agent's own environment: enough to
 * find programs, a home and who it runs as (Home Manager and other tools
 * read USER), a locale and a screen (its browser's DevTools
 * and busy marker included, and its desktop's session bus and accessibility settings, so an
 * app a child opens on the screen shows the desktop tools its AT-SPI tree),
 * and nothing else. The rest of
 * its environment (where its credentials are, anything a launcher left) stays
 * with it; a child is given more only by name, by whoever starts it.
 */
export const baseline = [
  'PATH',
  'HOME',
  'USER',
  'LANG',
  'TZ',
  'DISPLAY',
  'PULSE_SERVER',
  'XDG_RUNTIME_DIR',
  'DBUS_SESSION_BUS_ADDRESS',
  'GSETTINGS_SCHEMA_DIR',
  'ACCESSIBILITY_ENABLED',
  'MUPPET_BROWSER_CDP_URL',
  'MUPPET_BROWSER_BUSY_DIRECTORY',
  'MUPPET_BROWSER_NETWORK_FILE',
  nativeLibraryPathVariable,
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
