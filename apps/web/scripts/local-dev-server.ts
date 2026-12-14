import type { ClientRequest, IncomingMessage } from 'node:http';
import type { ProxyOptions, ServerOptions } from 'vite';

/**
 * Forward the page's own requests without an Origin, as a server-side client
 * would send them. The stack refuses a cookie socket whose Origin is neither a
 * Macro origin nor its own host, and behind this proxy its host is the target,
 * never the MagicDNS name the browser used. Another page's Origin goes through
 * unchanged, so the stack still refuses it.
 */
export function dropOwnOrigin(
  proxyReq: Pick<ClientRequest, 'removeHeader'>,
  req: Pick<IncomingMessage, 'headers'>
) {
  const { origin, host } = req.headers;
  if (!origin || !host || !URL.canParse(origin)) return;
  if (new URL(origin).host === host.toLowerCase())
    proxyReq.removeHeader('origin');
}

/** The stack's backend address is server-only; browsers use the Vite origin. */
export function localDevServer(
  env: Record<string, string | undefined>
): Pick<ServerOptions, 'hmr' | 'proxy' | 'allowedHosts'> {
  // Browser dev follows the page's host, port and ws/wss protocol, including
  // reverse proxies. Native development can still supply its device host.
  const hmr: ServerOptions['hmr'] = env.TAURI_DEV_HOST
    ? { host: env.TAURI_DEV_HOST, protocol: 'ws' }
    : undefined;
  const target = env.MACRO_LOCAL_BACKEND_PROXY;
  if (!target) return { hmr };

  const routes = env.MACRO_LOCAL_BACKEND_ROUTES?.split(',');
  if (
    !routes?.length ||
    routes.some((route) => !/^\/[a-z0-9-]+$/.test(route))
  ) {
    throw new Error(
      'MACRO_LOCAL_BACKEND_ROUTES must list backend path prefixes'
    );
  }

  return {
    hmr,
    // The launcher calls hostname; localhost and IPs remain Vite defaults.
    // Like devHttps, also admit MagicDNS names, so the stack can be reached
    // through Tailscale Serve (https://<machine>.<tailnet>.ts.net:<port>).
    allowedHosts: [
      ...(env.MACRO_LOCAL_HOSTNAME
        ? [env.MACRO_LOCAL_HOSTNAME.toLowerCase()]
        : []),
      '.ts.net',
    ],
    proxy: Object.fromEntries(
      routes.map((route) => [
        // Include bare WebSocket paths, but not /authentic or /sync-other.
        `^${route}(?:/|\\?|$)`,
        // Use the backend hostname for TLS SNI/certificate verification;
        // xfwd still records the browser's original host.
        proxyOptions(target),
      ])
    ),
  };
}

function proxyOptions(target: string): ProxyOptions {
  return {
    target,
    ws: true,
    xfwd: true,
    changeOrigin: true,
    configure: (proxy) => {
      proxy.on('proxyReq', dropOwnOrigin);
      proxy.on('proxyReqWs', dropOwnOrigin);
    },
  };
}

/**
 * The line the dev server prints under its URLs: where this build's flags are
 * flipped. A local stack's flagPig dashboard sits behind the stack's proxy;
 * without one, flagPig's own port (`SERVER_HOSTS.flagpig`).
 */
export function featureFlagsLine(env: Record<string, string | undefined>): string {
  if (env.VITE_FEATURE_FLAGS_SOURCE !== 'flagpig') return 'feature flags: PostHog';

  const proxy = env.MACRO_LOCAL_BACKEND_PROXY;
  const dashboard = proxy ? `${proxy}/flagpig/` : 'http://localhost:8486/';
  return `feature flags: ${dashboard}`;
}
