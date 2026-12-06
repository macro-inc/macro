/**
 * What may be on a shared screen, as one pure verdict per URL. The agent's
 * browser is signed in to whatever it signs in to, and a share shows it to
 * everyone on the call and into recordings. So these pages are never shown,
 * whoever asks, with no override: mail (Macro's own included), password
 * managers and vaults (Macro's passwords view included), billing and payment
 * pages, login, key, token and security-settings pages, and anything private
 * by scheme or by name. What a public name resolves to isn't checked.
 */

export type ShareRule =
  | 'invalid-url'
  | 'scheme'
  | 'credentials'
  | 'private-host'
  | 'mail'
  | 'passwords'
  | 'billing'
  | 'account-security';

/** `host` is what is said out loud: the page's hostname, or empty when it has none. */
export type ShareVerdict =
  | { readonly ok: true; readonly host: string }
  | { readonly ok: false; readonly rule: ShareRule; readonly host: string };

/** The one page that isn't on the web and may still be shown: what a new tab opens on. */
const blankPage = 'about:blank';

const hosts: readonly (readonly [rule: ShareRule, pattern: RegExp])[] = [
  [
    'mail',
    /(^|\.)(?:mail|webmail|inbox|gmail|outlook|hotmail|protonmail|proton|fastmail|agentmail|superhuman|hey)\./,
  ],
  [
    'passwords',
    /(^|\.)(?:1password|bitwarden|lastpass|dashlane|keepersecurity|nordpass|roboform|doppler|infisical|vault)\.|^passwords\.google\.com$/,
  ],
  [
    'billing',
    /^(?:dashboard|billing|connect)\.stripe\.com$|(^|\.)paypal\.com$|^(?:pay|payments)\.google\.com$|(^|\.)billing\./,
  ],
  [
    'account-security',
    /^(?:accounts?|myaccount|appleid|login|signin|auth|sso|id)\.|^admin\.google\.com$/,
  ],
];

/**
 * Path segments that mark a page where a route starts: the first segment of
 * the path or the hash, or one after `app` or a split's `~`. So Macro's mail
 * (`/app/mail`, the older `/app/email`, `/app/md/x/~/mail/y`) and passwords
 * view (`/app/passwords`) are caught, and a repository's `src/auth/login`
 * folder or a wiki's `/wiki/Email` isn't.
 */
const segments: readonly (readonly [rule: ShareRule, names: RegExp])[] = [
  ['mail', /^(?:mail|email|webmail|inbox|mailbox)$/],
  ['passwords', /^(?:password-manager|passwords|vault|secrets)$/],
  [
    'billing',
    /^(?:billing|invoices?|payments?|payment-methods|payment_methods|checkout|wallet)$/,
  ],
  [
    'account-security',
    /^(?:login|log-in|signin|sign-in|sso|oauth2?|authorize|2fa|mfa|api-?keys|api_keys|api-tokens|access-tokens)$/,
  ],
];

/** Segments that name a secret page wherever they are: cloud consoles' secret stores and token pages. */
const anywhere: readonly (readonly [rule: ShareRule, names: RegExp])[] = [
  ['passwords', /^(?:secretsmanager|secret-manager)$/],
  [
    'account-security',
    /^(?:personal-access-tokens|personal_access_tokens|security_credentials)$/,
  ],
];

/**
 * A settings-like segment near the start (`github.com/settings`,
 * `github.com/organizations/x/settings`): every segment after it counts,
 * and these too, which elsewhere are just words (a piano's `/keys`).
 */
const settings =
  /^(?:settings|user_settings|account|preferences|profile|admin|user)$/;
const settingsWithin = 3;
const settingsPages =
  /^(?:tokens|keys|security|ssh|gpg|password|passwords|credentials|developers)$/;

/** Names that only resolve on a private network, or wildcard names that resolve to any address in them. */
const privateSuffixes = [
  '.localhost',
  '.local',
  '.lan',
  '.home',
  '.home.arpa',
  '.internal',
  '.intranet',
  '.corp',
  '.test',
  '.invalid',
  '.onion',
  '.ts.net',
  '.nip.io',
  '.sslip.io',
  '.localtest.me',
  '.lvh.me',
];

const privateIpv4 = (host: string): boolean => {
  const parts = host.split('.');
  const numeric = parts.every((part) => /^\d+$/.test(part));
  if (parts.length !== 4 || !numeric) return false;

  const [a = -1, b = -1] = parts.map(Number);
  return (
    a === 0 ||
    a === 10 ||
    a === 127 ||
    (a === 169 && b === 254) ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    // Carrier-grade NAT, which is where Tailscale's addresses are.
    (a === 100 && b >= 64 && b <= 127)
  );
};

/**
 * A host only a private network reaches. WHATWG URL already turned decimal,
 * octal and hex IPv4 into dotted form. A name with no dot is an intranet
 * name; an IPv6 literal is refused outright.
 */
const privateHost = (host: string): boolean =>
  host === '' ||
  !host.includes('.') ||
  host.includes(':') ||
  privateSuffixes.some((suffix) => host.endsWith(suffix)) ||
  privateIpv4(host);

const parsed = (raw: string): URL | undefined => {
  try {
    return new URL(raw);
  } catch {
    return undefined;
  }
};

/** Decoded twice so `%252F` can't hide a slash; once, or not at all, when that isn't valid (`50%25-off`). */
const decoded = (part: string): string => {
  for (const text of [part.replace(/%25/gi, '%'), part])
    try {
      return decodeURIComponent(text);
    } catch {
      // A `%` that isn't an escape: try the next way.
    }
  return part;
};

/**
 * The path and the hash (a single-page app's route can live in the hash),
 * each as lowercase segments, with a file extension and path parameters
 * dropped (`login.php` and `login;jsessionid=1` are `login`).
 */
const routes = (url: URL): readonly (readonly string[])[] =>
  [url.pathname, url.hash.replace(/^#/, '')].map((part) =>
    decoded(part)
      .toLowerCase()
      .split(/[/?#&]/)
      .map((segment) =>
        segment.replace(/;.*$/, '').replace(/\.(?:php|html?|aspx?|jsp|do)$/, '')
      )
      .filter((segment) => segment !== '')
  );

const matching = (
  table: readonly (readonly [rule: ShareRule, names: RegExp])[],
  segment: string
): ShareRule | undefined => table.find(([, names]) => names.test(segment))?.[0];

const routeRule = (route: readonly string[]): ShareRule | undefined => {
  let underSettings = false;
  for (const [index, segment] of route.entries()) {
    const previous = route[index - 1];
    const leading =
      index === 0 || previous === 'app' || previous === '~' || underSettings;
    const rule =
      matching(anywhere, segment) ??
      (leading ? matching(segments, segment) : undefined);
    if (rule !== undefined) return rule;
    if (underSettings && settingsPages.test(segment)) return 'account-security';

    if (index < settingsWithin && settings.test(segment)) underSettings = true;
  }
  return undefined;
};

/** May this page be on a shared screen? No override for anyone. */
export const shareVerdict = (raw: string): ShareVerdict => {
  const url = parsed(raw);
  if (url === undefined) return { ok: false, rule: 'invalid-url', host: '' };
  if (url.href === blankPage) return { ok: true, host: '' };

  const web = url.protocol === 'http:' || url.protocol === 'https:';
  if (!web) return { ok: false, rule: 'scheme', host: '' };

  const host = url.hostname
    .replace(/\.+$/, '')
    .replace(/^\[|\]$/g, '')
    .toLowerCase();
  // A password in the address bar is on screen.
  if (url.username !== '' || url.password !== '')
    return { ok: false, rule: 'credentials', host };
  if (privateHost(host)) return { ok: false, rule: 'private-host', host };

  for (const [rule, pattern] of hosts)
    if (pattern.test(host)) return { ok: false, rule, host };

  for (const route of routes(url)) {
    const rule = routeRule(route);
    if (rule !== undefined) return { ok: false, rule, host };
  }
  return { ok: true, host };
};
