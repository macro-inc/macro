/**
 * Macro CLA signing worker.
 *
 * Routes:
 *   GET /cla           – the CLA text with a "Sign with GitHub" link
 *                        (?signed=1 renders the post-signature confirmation)
 *   GET /cla/callback  – GitHub OAuth callback; records the signature
 *   GET /cla/check     – bearer-gated lookup for the enforcement Action
 *
 * Cron: weekly full-table JSON dump to R2.
 *
 * Design constraints (see the spec / README): no sessions, no framework, no
 * client JS. Signatures are keyed on GitHub's immutable numeric user ID and
 * versioned against the CLA text; the store is append-only. The OAuth token
 * is requested with zero scopes, used for exactly one API call, and never
 * stored. Every failure mode resolves to "not signed".
 */

// Bundled as a text module (see `rules` in wrangler.jsonc) so the served text
// and CLA_VERSION deploy atomically and can never drift.
import claMarkdown from "../CLA.md";

export interface Env {
  DB: D1Database;
  EXPORTS: R2Bucket;
  GITHUB_CLIENT_ID: string;
  GITHUB_CLIENT_SECRET: string;
  CHECK_API_KEY: string;
  CLA_VERSION: string;
}

const STATE_COOKIE = "cla_oauth_state";
/// Signing must complete within this window or the state cookie expires.
const STATE_COOKIE_MAX_AGE_SECONDS = 600;

const RECEIPT_COOKIE = "cla_receipt";
/// How long the confirmation page stays viewable after signing. Short: it is
/// a receipt for the person who just signed, not a durable record — the D1
/// row is the record.
const RECEIPT_COOKIE_MAX_AGE_SECONDS = 600;

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method !== "GET") {
      return new Response("method not allowed", { status: 405 });
    }
    const url = new URL(request.url);
    switch (url.pathname) {
      case "/cla":
        return claPage(request, url, env);
      case "/cla/callback":
        return callback(request, url, env);
      case "/cla/check":
        return check(request, url, env);
      default:
        return new Response("not found", { status: 404 });
    }
  },

  async scheduled(_controller: ScheduledController, env: Env): Promise<void> {
    await exportSignatures(env);
  },
} satisfies ExportedHandler<Env>;

// ---------------------------------------------------------------------------
// GET /cla

async function claPage(request: Request, url: URL, env: Env): Promise<Response> {
  // Post-callback redirect target: refreshing this page never replays the
  // OAuth code exchange. The receipt cookie — not the query string — is what
  // authorizes the confirmation, so `?signed=1` alone renders nothing; an
  // absent or invalid receipt just falls through to the agreement.
  if (url.searchParams.get("signed") === "1") {
    const receipt = await readReceipt(env, readCookie(request, RECEIPT_COOKIE));
    if (receipt) {
      return confirmationPage(receipt, env);
    }
  }

  const nonce = randomHex(16);
  const signature = await hmacHex(env.GITHUB_CLIENT_SECRET, nonce);
  const authorizeUrl =
    "https://github.com/login/oauth/authorize" +
    `?client_id=${encodeURIComponent(env.GITHUB_CLIENT_ID)}` +
    `&state=${nonce}`;

  const body = pageShell(
    "Macro Contributor License Agreement",
    `${renderMarkdown(claMarkdown)}
     <div class="sign">
       <a class="button" href="${escapeHtml(authorizeUrl)}" rel="nofollow">Sign with GitHub</a>
       <p class="fine">Signing in with GitHub records your agreement to version
       ${escapeHtml(env.CLA_VERSION)} of this document against your GitHub
       account's numeric user ID, along with the time of signing and the IP
       address the signature was submitted from. We request no OAuth scopes —
       only your public GitHub identity.</p>
     </div>`,
  );

  return htmlResponse(body, 200, {
    // Standard CSRF handling: the nonce round-trips through GitHub as
    // `state` and must match this HMAC-signed, short-lived cookie.
    "Set-Cookie":
      `${STATE_COOKIE}=${nonce}.${signature}; Max-Age=${STATE_COOKIE_MAX_AGE_SECONDS}; ` +
      "Path=/cla; Secure; HttpOnly; SameSite=Lax",
  });
}

function confirmationPage(receipt: Receipt, env: Env): Response {
  // Display-only echo of what the callback just wrote; the D1 row is the
  // record.
  const who = ` as <strong>@${escapeHtml(receipt.login)}</strong>`;
  const when = receipt.signed_at
    ? ` on <strong>${escapeHtml(receipt.signed_at)}</strong>`
    : "";
  const body = pageShell(
    "CLA signed",
    `<h1>Signed &#10003;</h1>
     <p>You signed version <strong>${escapeHtml(env.CLA_VERSION)}</strong> of the
     Macro Contributor License Agreement${who}${when}. This covers all your
     future contributions — no need to sign again.</p>
     <p>If a pull request of yours has a red <code>cla</code> check, comment
     <code>/macro-cla check</code> on it and the check will re-run.</p>
     <p><a href="/cla">View the agreement</a></p>`,
  );
  return htmlResponse(body, 200);
}

// ---------------------------------------------------------------------------
// GET /cla/callback

async function callback(request: Request, url: URL, env: Env): Promise<Response> {
  const code = url.searchParams.get("code");
  const state = url.searchParams.get("state");
  if (!code || !state) {
    return errorPage("Missing OAuth parameters.", 400);
  }

  const cookie = readCookie(request, STATE_COOKIE);
  if (!cookie || !(await verifyState(env, cookie, state))) {
    return errorPage("State verification failed. Your signing session may have expired.", 403);
  }

  const tokenResponse = await fetch("https://github.com/login/oauth/access_token", {
    method: "POST",
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify({
      client_id: env.GITHUB_CLIENT_ID,
      client_secret: env.GITHUB_CLIENT_SECRET,
      code,
    }),
  });
  if (!tokenResponse.ok) {
    return errorPage("GitHub rejected the sign-in code exchange.", 502);
  }
  const token = ((await tokenResponse.json()) as { access_token?: string }).access_token;
  if (!token) {
    return errorPage("GitHub did not return an access token.", 502);
  }

  // The token's only use. It is never stored.
  const userResponse = await fetch("https://api.github.com/user", {
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: "application/vnd.github+json",
      "User-Agent": "macro-cla-worker",
      "X-GitHub-Api-Version": "2022-11-28",
    },
  });
  if (!userResponse.ok) {
    return errorPage("Could not read your GitHub identity.", 502);
  }
  const user = (await userResponse.json()) as { id: number; login: string };
  if (typeof user.id !== "number" || typeof user.login !== "string") {
    return errorPage("GitHub returned an unexpected identity payload.", 502);
  }

  // INSERT OR IGNORE makes re-signing the same version idempotent: the
  // original row (and its signed_at) stands.
  await env.DB.prepare(
    "INSERT OR IGNORE INTO signatures (github_id, github_login, cla_version, signed_at, ip) VALUES (?1, ?2, ?3, ?4, ?5)",
  )
    .bind(
      user.id,
      user.login,
      env.CLA_VERSION,
      new Date().toISOString(),
      request.headers.get("CF-Connecting-IP"),
    )
    .run();

  const row = await env.DB.prepare(
    "SELECT signed_at FROM signatures WHERE github_id = ?1 AND cla_version = ?2",
  )
    .bind(user.id, env.CLA_VERSION)
    .first<{ signed_at: string }>();

  const confirmation = new URL("/cla", url.origin);
  confirmation.searchParams.set("signed", "1");

  const headers = new Headers({ Location: confirmation.toString() });
  headers.append(
    "Set-Cookie",
    `${STATE_COOKIE}=; Max-Age=0; Path=/cla; Secure; HttpOnly; SameSite=Lax`,
  );
  headers.append(
    "Set-Cookie",
    `${RECEIPT_COOKIE}=${await issueReceipt(env, {
      login: user.login,
      signed_at: row?.signed_at ?? "",
    })}; Max-Age=${RECEIPT_COOKIE_MAX_AGE_SECONDS}; ` +
      "Path=/cla; Secure; HttpOnly; SameSite=Lax",
  );
  return new Response(null, { status: 302, headers });
}

/// What the confirmation page displays back to the signer.
interface Receipt {
  login: string;
  signed_at: string;
}

/// Mint an HMAC-signed confirmation receipt. Without this the confirmation
/// page would render from query parameters, letting anyone craft a URL that
/// claims any account signed. Enforcement never reads this — it reads D1 —
/// but a receipt people screenshot should not be forgeable.
async function issueReceipt(env: Env, receipt: Receipt): Promise<string> {
  const payload = base64UrlEncode(JSON.stringify(receipt));
  return `${payload}.${await hmacHex(env.GITHUB_CLIENT_SECRET, payload)}`;
}

/// Verify and decode a receipt cookie. Any tampering, truncation, or garbage
/// resolves to `null`, which renders the agreement instead of a confirmation.
async function readReceipt(env: Env, cookie: string | null): Promise<Receipt | null> {
  if (!cookie) {
    return null;
  }
  const separator = cookie.lastIndexOf(".");
  if (separator <= 0) {
    return null;
  }
  const payload = cookie.slice(0, separator);
  const signature = cookie.slice(separator + 1);
  const expected = await hmacHex(env.GITHUB_CLIENT_SECRET, payload);
  if (!(await timingSafeEqualStrings(signature, expected))) {
    return null;
  }
  try {
    const parsed = JSON.parse(base64UrlDecode(payload)) as Partial<Receipt>;
    if (typeof parsed.login !== "string" || typeof parsed.signed_at !== "string") {
      return null;
    }
    return { login: parsed.login, signed_at: parsed.signed_at };
  } catch {
    return null;
  }
}

async function verifyState(env: Env, cookie: string, state: string): Promise<boolean> {
  const separator = cookie.lastIndexOf(".");
  if (separator <= 0) {
    return false;
  }
  const nonce = cookie.slice(0, separator);
  const signature = cookie.slice(separator + 1);
  const expected = await hmacHex(env.GITHUB_CLIENT_SECRET, nonce);
  return (await timingSafeEqualStrings(signature, expected)) && (await timingSafeEqualStrings(state, nonce));
}

// ---------------------------------------------------------------------------
// GET /cla/check

async function check(request: Request, url: URL, env: Env): Promise<Response> {
  const authorization = request.headers.get("Authorization") ?? "";
  const presented = authorization.startsWith("Bearer ") ? authorization.slice("Bearer ".length) : "";
  if (!presented || !(await timingSafeEqualStrings(presented, env.CHECK_API_KEY))) {
    return new Response("unauthorized", { status: 401 });
  }

  const githubId = url.searchParams.get("github_id") ?? "";
  if (!/^\d+$/.test(githubId)) {
    return new Response("github_id must be a numeric GitHub user id", { status: 400 });
  }

  // Strict versioning policy: only current-version rows pass. If a CLA bump
  // decides to grandfather earlier versions (or a CCLA `ccla:<company>` tag),
  // widen this to a `cla_version IN (...)` allowlist — that decision is made
  // at bump time, never implicitly.
  const row = await env.DB.prepare(
    "SELECT cla_version FROM signatures WHERE github_id = ?1 AND cla_version = ?2",
  )
    .bind(Number(githubId), env.CLA_VERSION)
    .first<{ cla_version: string }>();

  return Response.json(
    row ? { signed: true, version: row.cla_version } : { signed: false, version: null },
  );
}

// ---------------------------------------------------------------------------
// Weekly R2 export

async function exportSignatures(env: Env): Promise<void> {
  const { results } = await env.DB.prepare(
    "SELECT github_id, github_login, cla_version, signed_at, ip FROM signatures ORDER BY signed_at",
  ).all();
  const day = new Date().toISOString().slice(0, 10);
  await env.EXPORTS.put(`cla-signatures/${day}.json`, JSON.stringify(results, null, 2), {
    httpMetadata: { contentType: "application/json" },
  });
}

// ---------------------------------------------------------------------------
// Crypto helpers

function randomHex(bytes: number): string {
  const buffer = new Uint8Array(bytes);
  crypto.getRandomValues(buffer);
  return hex(buffer);
}

async function hmacHex(secret: string, message: string): Promise<string> {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const signature = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(message));
  return hex(new Uint8Array(signature));
}

/// Constant-time string comparison. Hashing both sides first equalizes the
/// lengths `timingSafeEqual` requires without leaking length information.
async function timingSafeEqualStrings(a: string, b: string): Promise<boolean> {
  const encoder = new TextEncoder();
  const [digestA, digestB] = await Promise.all([
    crypto.subtle.digest("SHA-256", encoder.encode(a)),
    crypto.subtle.digest("SHA-256", encoder.encode(b)),
  ]);
  return crypto.subtle.timingSafeEqual(digestA, digestB);
}

// Receipt payloads are ASCII by construction (GitHub logins and ISO
// timestamps), so btoa/atob are safe here.
function base64UrlEncode(text: string): string {
  return btoa(text).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

function base64UrlDecode(text: string): string {
  const padded = text.replaceAll("-", "+").replaceAll("_", "/");
  return atob(padded + "=".repeat((4 - (padded.length % 4)) % 4));
}

function hex(buffer: Uint8Array): string {
  return Array.from(buffer, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function readCookie(request: Request, name: string): string | null {
  const header = request.headers.get("Cookie") ?? "";
  for (const part of header.split(";")) {
    const [key, ...rest] = part.trim().split("=");
    if (key === name) {
      return rest.join("=");
    }
  }
  return null;
}

// ---------------------------------------------------------------------------
// Rendering. A deliberately tiny markdown subset (headings, paragraphs,
// lists, hr, bold, code, links) — enough for CLA.md, which we author. Input
// is HTML-escaped before any markup is applied.

function renderMarkdown(markdown: string): string {
  const out: string[] = [];
  let list: "ul" | "ol" | null = null;
  let paragraph: string[] = [];

  const closeList = () => {
    if (list) {
      out.push(`</${list}>`);
      list = null;
    }
  };
  const closeParagraph = () => {
    if (paragraph.length > 0) {
      out.push(`<p>${inlineMarkdown(paragraph.join(" "))}</p>`);
      paragraph = [];
    }
  };

  for (const rawLine of markdown.split("\n")) {
    const line = rawLine.trimEnd();
    const heading = /^(#{1,6}) +(.*)$/.exec(line);
    const bullet = /^[-*] +(.*)$/.exec(line);
    const numbered = /^\d+\. +(.*)$/.exec(line);

    if (line === "") {
      closeParagraph();
      closeList();
    } else if (/^-{3,}$/.test(line)) {
      closeParagraph();
      closeList();
      out.push("<hr>");
    } else if (heading) {
      closeParagraph();
      closeList();
      const level = heading[1].length;
      out.push(`<h${level}>${inlineMarkdown(heading[2])}</h${level}>`);
    } else if (bullet || numbered) {
      closeParagraph();
      const kind = bullet ? "ul" : "ol";
      if (list !== kind) {
        closeList();
        out.push(`<${kind}>`);
        list = kind;
      }
      out.push(`<li>${inlineMarkdown((bullet ?? numbered)![1])}</li>`);
    } else if (list) {
      // Hard-wrapped continuation of the previous list item.
      const last = out.pop()!;
      out.push(last.replace(/<\/li>$/, ` ${inlineMarkdown(line.trim())}</li>`));
    } else {
      paragraph.push(line);
    }
  }
  closeParagraph();
  closeList();
  return out.join("\n");
}

function inlineMarkdown(text: string): string {
  return escapeHtml(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(
      /\[([^\]]+)\]\((https?:\/\/[^)\s]+)\)/g,
      '<a href="$2" rel="noopener noreferrer">$1</a>',
    );
}

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

// The Macro M mark (apps/web/src/components/icon/macro-logo.svg), inlined so
// the page stays a single self-contained response.
const LOGO_SVG = `<svg width="34" height="34" fill="currentColor" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
  <path d="M0.611 9.818L0.556 9.842L0.504 9.870L0.453 9.901L0.404 9.935L0.358 9.972L0.314 10.012L0.273 10.056L0.235 10.101L0.200 10.149L0.168 10.200L0.140 10.252L0.115 10.306L0.094 10.362L0.077 10.419L0.063 10.477L0.053 10.535L0.047 10.594L0.045 10.654L0.045 16.617L0.047 16.679L0.054 16.740L0.064 16.801L0.079 16.862L0.098 16.921L0.121 16.978L0.191 17.139L0.217 17.191L0.245 17.243L0.277 17.292L0.312 17.339L0.350 17.383L0.391 17.425L2.559 19.515L2.601 19.554L2.646 19.590L2.693 19.622L2.742 19.652L2.793 19.678L2.846 19.702L2.899 19.722L2.954 19.738L3.010 19.751L3.067 19.760L3.124 19.766L3.181 19.767L3.239 19.766L3.296 19.760L3.352 19.751L3.408 19.739L3.464 19.723L3.517 19.703L4.358 19.367L4.412 19.344L4.465 19.316L4.516 19.285L4.565 19.251L4.611 19.214L4.655 19.173L4.696 19.130L4.734 19.085L4.769 19.036L4.801 18.986L4.829 18.934L4.854 18.880L4.875 18.824L4.892 18.767L4.906 18.709L4.916 18.650L4.922 18.591L4.924 18.532L4.924 12.475L4.922 12.415L4.916 12.355L4.906 12.295L4.891 12.237L4.874 12.179L4.852 12.123L4.826 12.068L4.797 12.015L4.765 11.965L4.729 11.916L4.690 11.870L4.648 11.827L2.407 9.670L2.365 9.632L2.320 9.596L2.273 9.563L2.224 9.534L2.173 9.507L2.120 9.484L2.067 9.464L2.012 9.448L1.956 9.435L1.899 9.426L1.842 9.420L1.785 9.419L1.728 9.420L1.670 9.426L1.614 9.435L1.558 9.447L1.503 9.463L1.449 9.483Z"/>
  <path d="M4.123 10.184L4.125 10.244L4.131 10.304L4.141 10.364L4.156 10.422L4.173 10.480L4.195 10.536L4.221 10.591L4.250 10.644L4.282 10.694L4.318 10.743L4.357 10.789L4.399 10.832L5.025 11.435L5.038 11.448L5.080 11.491L5.105 11.518L5.144 11.564L5.166 11.592L5.202 11.641L5.223 11.671L5.255 11.722L5.274 11.753L5.303 11.806L5.320 11.839L5.345 11.893L5.359 11.927L5.381 11.983L5.393 12.017L5.411 12.075L5.421 12.110L5.435 12.169L5.442 12.205L5.452 12.264L5.457 12.300L5.463 12.360L5.465 12.397L5.467 12.457L5.468 12.475L5.468 12.791L5.470 12.851L5.476 12.911L5.486 12.971L5.500 13.029L5.518 13.087L5.539 13.143L5.565 13.198L5.594 13.251L5.626 13.301L5.662 13.350L5.701 13.396L5.743 13.439L12.073 19.543L12.115 19.582L12.160 19.617L12.207 19.650L12.256 19.680L12.307 19.706L12.360 19.730L12.413 19.749L12.468 19.766L12.524 19.779L12.581 19.788L12.638 19.794L12.695 19.795L12.753 19.794L12.810 19.788L12.867 19.779L12.922 19.767L12.978 19.751L13.031 19.731L13.872 19.396L13.926 19.372L13.979 19.344L14.030 19.313L14.078 19.279L14.125 19.242L14.169 19.201L14.210 19.158L14.248 19.113L14.283 19.064L14.315 19.014L14.343 18.962L14.368 18.908L14.389 18.852L14.406 18.795L14.420 18.737L14.430 18.678L14.436 18.619L14.438 18.560L14.437 12.502L14.435 12.442L14.429 12.382L14.419 12.322L14.405 12.264L14.387 12.206L14.365 12.150L14.340 12.095L14.311 12.042L14.278 11.992L14.242 11.943L14.203 11.897L14.161 11.854L6.486 4.457L6.444 4.418L6.399 4.382L6.352 4.350L6.303 4.320L6.252 4.294L6.199 4.270L6.146 4.251L6.091 4.234L6.035 4.221L5.978 4.212L5.921 4.207L5.864 4.205L5.806 4.206L5.749 4.212L5.693 4.221L5.637 4.233L5.582 4.249L5.528 4.269L4.689 4.604L4.635 4.628L4.582 4.656L4.531 4.687L4.482 4.721L4.436 4.758L4.392 4.798L4.351 4.842L4.313 4.887L4.278 4.935L4.246 4.986L4.218 5.038L4.193 5.092L4.172 5.148L4.155 5.205L4.141 5.263L4.131 5.321L4.125 5.381L4.123 5.440Z"/>
  <path d="M13.639 10.205L13.641 10.265L13.647 10.325L13.657 10.385L13.671 10.443L13.689 10.501L13.711 10.557L13.736 10.612L13.765 10.665L13.798 10.715L13.834 10.764L13.873 10.810L13.915 10.853L14.543 11.458L14.556 11.471L14.598 11.514L14.622 11.542L14.661 11.588L14.684 11.616L14.720 11.665L14.741 11.695L14.773 11.746L14.792 11.778L14.821 11.830L14.838 11.863L14.863 11.918L14.878 11.952L14.899 12.008L14.911 12.043L14.929 12.100L14.939 12.136L14.953 12.194L14.960 12.230L14.970 12.290L14.975 12.326L14.981 12.386L14.984 12.423L14.986 12.483L14.986 12.502L14.986 12.795L14.988 12.855L14.994 12.915L15.004 12.975L15.018 13.033L15.036 13.091L15.058 13.147L15.083 13.202L15.112 13.255L15.145 13.305L15.181 13.354L15.220 13.400L15.262 13.443L21.592 19.543L21.634 19.582L21.679 19.618L21.726 19.650L21.775 19.680L21.826 19.706L21.879 19.730L21.932 19.750L21.987 19.766L22.043 19.779L22.100 19.788L22.157 19.793L22.214 19.795L22.272 19.794L22.329 19.788L22.385 19.779L22.441 19.767L22.496 19.751L22.550 19.731L23.389 19.396L23.443 19.372L23.496 19.344L23.547 19.313L23.596 19.279L23.642 19.242L23.686 19.202L23.727 19.158L23.765 19.113L23.800 19.065L23.832 19.014L23.860 18.962L23.885 18.908L23.906 18.852L23.923 18.795L23.937 18.737L23.947 18.679L23.953 18.619L23.955 18.560L23.955 12.611L23.953 12.551L23.947 12.492L23.937 12.433L23.923 12.375L23.905 12.317L23.884 12.261L23.809 12.083L23.783 12.028L23.754 11.975L23.721 11.924L23.685 11.875L23.646 11.829L23.604 11.785L16.003 4.457L15.961 4.418L15.916 4.383L15.869 4.350L15.820 4.320L15.769 4.294L15.716 4.270L15.663 4.251L15.608 4.234L15.552 4.221L15.495 4.212L15.438 4.207L15.381 4.205L15.323 4.206L15.266 4.212L15.209 4.221L15.154 4.233L15.098 4.249L15.045 4.269L14.205 4.604L14.151 4.628L14.098 4.656L14.047 4.687L13.998 4.721L13.952 4.758L13.908 4.799L13.867 4.842L13.829 4.887L13.794 4.936L13.762 4.986L13.734 5.038L13.709 5.092L13.688 5.148L13.671 5.205L13.657 5.263L13.647 5.321L13.641 5.381L13.639 5.440Z"/>
</svg>`;

// The app's favicon (apps/web/public/macro-favicon.svg) in white, inlined as
// a data URI so the worker serves a single self-contained page.
const FAVICON_DATA_URI =
  "data:image/svg+xml," +
  "%3Csvg width='100%25' height='100%25' fill='%23ffffff' viewBox='0 0 24 24' xmlns='http://www.w3.org/2000/svg'%3E" +
  "%3Cpath d='M0.611 9.818L0.556 9.842L0.504 9.870L0.453 9.901L0.404 9.935L0.358 9.972L0.314 10.012L0.273 10.056L0.235 10.101L0.200 10.149L0.168 10.200L0.140 10.252L0.115 10.306L0.094 10.362L0.077 10.419L0.063 10.477L0.053 10.535L0.047 10.594L0.045 10.654L0.045 16.617L0.047 16.679L0.054 16.740L0.064 16.801L0.079 16.862L0.098 16.921L0.121 16.978L0.191 17.139L0.217 17.191L0.245 17.243L0.277 17.292L0.312 17.339L0.350 17.383L0.391 17.425L2.559 19.515L2.601 19.554L2.646 19.590L2.693 19.622L2.742 19.652L2.793 19.678L2.846 19.702L2.899 19.722L2.954 19.738L3.010 19.751L3.067 19.760L3.124 19.766L3.181 19.767L3.239 19.766L3.296 19.760L3.352 19.751L3.408 19.739L3.464 19.723L3.517 19.703L4.358 19.367L4.412 19.344L4.465 19.316L4.516 19.285L4.565 19.251L4.611 19.214L4.655 19.173L4.696 19.130L4.734 19.085L4.769 19.036L4.801 18.986L4.829 18.934L4.854 18.880L4.875 18.824L4.892 18.767L4.906 18.709L4.916 18.650L4.922 18.591L4.924 18.532L4.924 12.475L4.922 12.415L4.916 12.355L4.906 12.295L4.891 12.237L4.874 12.179L4.852 12.123L4.826 12.068L4.797 12.015L4.765 11.965L4.729 11.916L4.690 11.870L4.648 11.827L2.407 9.670L2.365 9.632L2.320 9.596L2.273 9.563L2.224 9.534L2.173 9.507L2.120 9.484L2.067 9.464L2.012 9.448L1.956 9.435L1.899 9.426L1.842 9.420L1.785 9.419L1.728 9.420L1.670 9.426L1.614 9.435L1.558 9.447L1.503 9.463L1.449 9.483Z'/%3E" +
  "%3Cpath d='M4.123 10.184L4.125 10.244L4.131 10.304L4.141 10.364L4.156 10.422L4.173 10.480L4.195 10.536L4.221 10.591L4.250 10.644L4.282 10.694L4.318 10.743L4.357 10.789L4.399 10.832L5.025 11.435L5.038 11.448L5.080 11.491L5.105 11.518L5.144 11.564L5.166 11.592L5.202 11.641L5.223 11.671L5.255 11.722L5.274 11.753L5.303 11.806L5.320 11.839L5.345 11.893L5.359 11.927L5.381 11.983L5.393 12.017L5.411 12.075L5.421 12.110L5.435 12.169L5.442 12.205L5.452 12.264L5.457 12.300L5.463 12.360L5.465 12.397L5.467 12.457L5.468 12.475L5.468 12.791L5.470 12.851L5.476 12.911L5.486 12.971L5.500 13.029L5.518 13.087L5.539 13.143L5.565 13.198L5.594 13.251L5.626 13.301L5.662 13.350L5.701 13.396L5.743 13.439L12.073 19.543L12.115 19.582L12.160 19.617L12.207 19.650L12.256 19.680L12.307 19.706L12.360 19.730L12.413 19.749L12.468 19.766L12.524 19.779L12.581 19.788L12.638 19.794L12.695 19.795L12.753 19.794L12.810 19.788L12.867 19.779L12.922 19.767L12.978 19.751L13.031 19.731L13.872 19.396L13.926 19.372L13.979 19.344L14.030 19.313L14.078 19.279L14.125 19.242L14.169 19.201L14.210 19.158L14.248 19.113L14.283 19.064L14.315 19.014L14.343 18.962L14.368 18.908L14.389 18.852L14.406 18.795L14.420 18.737L14.430 18.678L14.436 18.619L14.438 18.560L14.437 12.502L14.435 12.442L14.429 12.382L14.419 12.322L14.405 12.264L14.387 12.206L14.365 12.150L14.340 12.095L14.311 12.042L14.278 11.992L14.242 11.943L14.203 11.897L14.161 11.854L6.486 4.457L6.444 4.418L6.399 4.382L6.352 4.350L6.303 4.320L6.252 4.294L6.199 4.270L6.146 4.251L6.091 4.234L6.035 4.221L5.978 4.212L5.921 4.207L5.864 4.205L5.806 4.206L5.749 4.212L5.693 4.221L5.637 4.233L5.582 4.249L5.528 4.269L4.689 4.604L4.635 4.628L4.582 4.656L4.531 4.687L4.482 4.721L4.436 4.758L4.392 4.798L4.351 4.842L4.313 4.887L4.278 4.935L4.246 4.986L4.218 5.038L4.193 5.092L4.172 5.148L4.155 5.205L4.141 5.263L4.131 5.321L4.125 5.381L4.123 5.440Z'/%3E" +
  "%3Cpath d='M13.639 10.205L13.641 10.265L13.647 10.325L13.657 10.385L13.671 10.443L13.689 10.501L13.711 10.557L13.736 10.612L13.765 10.665L13.798 10.715L13.834 10.764L13.873 10.810L13.915 10.853L14.543 11.458L14.556 11.471L14.598 11.514L14.622 11.542L14.661 11.588L14.684 11.616L14.720 11.665L14.741 11.695L14.773 11.746L14.792 11.778L14.821 11.830L14.838 11.863L14.863 11.918L14.878 11.952L14.899 12.008L14.911 12.043L14.929 12.100L14.939 12.136L14.953 12.194L14.960 12.230L14.970 12.290L14.975 12.326L14.981 12.386L14.984 12.423L14.986 12.483L14.986 12.502L14.986 12.795L14.988 12.855L14.994 12.915L15.004 12.975L15.018 13.033L15.036 13.091L15.058 13.147L15.083 13.202L15.112 13.255L15.145 13.305L15.181 13.354L15.220 13.400L15.262 13.443L21.592 19.543L21.634 19.582L21.679 19.618L21.726 19.650L21.775 19.680L21.826 19.706L21.879 19.730L21.932 19.750L21.987 19.766L22.043 19.779L22.100 19.788L22.157 19.793L22.214 19.795L22.272 19.794L22.329 19.788L22.385 19.779L22.441 19.767L22.496 19.751L22.550 19.731L23.389 19.396L23.443 19.372L23.496 19.344L23.547 19.313L23.596 19.279L23.642 19.242L23.686 19.202L23.727 19.158L23.765 19.113L23.800 19.065L23.832 19.014L23.860 18.962L23.885 18.908L23.906 18.852L23.923 18.795L23.937 18.737L23.947 18.679L23.953 18.619L23.955 18.560L23.955 12.611L23.953 12.551L23.947 12.492L23.937 12.433L23.923 12.375L23.905 12.317L23.884 12.261L23.809 12.083L23.783 12.028L23.754 11.975L23.721 11.924L23.685 11.875L23.646 11.829L23.604 11.785L16.003 4.457L15.961 4.418L15.916 4.383L15.869 4.350L15.820 4.320L15.769 4.294L15.716 4.270L15.663 4.251L15.608 4.234L15.552 4.221L15.495 4.212L15.438 4.207L15.381 4.205L15.323 4.206L15.266 4.212L15.209 4.221L15.154 4.233L15.098 4.249L15.045 4.269L14.205 4.604L14.151 4.628L14.098 4.656L14.047 4.687L13.998 4.721L13.952 4.758L13.908 4.799L13.867 4.842L13.829 4.887L13.794 4.936L13.762 4.986L13.734 5.038L13.709 5.092L13.688 5.148L13.671 5.205L13.657 5.263L13.647 5.321L13.641 5.381L13.639 5.440Z'/%3E" +
  "%3C/svg%3E";

function pageShell(title: string, content: string): string {
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="color-scheme" content="dark">
<link rel="icon" type="image/svg+xml" href="${FAVICON_DATA_URI}">
<title>${escapeHtml(title)}</title>
<style>
  body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Helvetica, Arial, sans-serif;
         line-height: 1.6; color: #c9c9cc; background: #1a1a1c; margin: 0; }
  main { max-width: 44rem; margin: 0 auto; padding: 3rem 1.5rem 5rem; }
  .logo { color: #fff; margin-bottom: 1.4rem; }
  h1, h2, strong { color: #f4f4f5; }
  h1 { font-size: 1.6rem; } h2 { font-size: 1.15rem; margin-top: 2.2rem; }
  a { color: #f4f4f5; }
  ul { padding-left: 1.3rem; }
  li { margin: 0.35rem 0; }
  code { background: #2a2a2e; color: #e7e7ea; padding: 0.1em 0.3em; border-radius: 3px; font-size: 0.9em; }
  hr { border: none; border-top: 1px solid #2b2b2e; margin: 2.2rem 0; }
  .sign { margin-top: 2.8rem; text-align: center; }
  .button { display: inline-block; background: #f4f4f5; color: #1a1a1c; text-decoration: none;
            padding: 0.7rem 1.6rem; border-radius: 6px; font-weight: 600; }
  .button:hover { background: #fff; }
  .fine { color: #8b8b90; font-size: 0.85rem; max-width: 34rem; margin: 1.1rem auto 0; }
</style>
</head>
<body>
<main>
<div class="logo">${LOGO_SVG}</div>
${content}
</main>
</body>
</html>`;
}

function htmlResponse(body: string, status: number, headers: Record<string, string> = {}): Response {
  return new Response(body, {
    status,
    headers: { "Content-Type": "text/html; charset=utf-8", ...headers },
  });
}

function errorPage(message: string, status: number): Response {
  return htmlResponse(
    pageShell(
      "CLA signing failed",
      `<h1>Something went wrong</h1>
       <p>${escapeHtml(message)}</p>
       <p><a href="/cla">Try again</a></p>`,
    ),
    status,
  );
}
