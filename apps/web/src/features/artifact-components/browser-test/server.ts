/**
 * Two origins, as in production: a host page in Macro's place, which frames
 * the artifact and sends it theme tokens, and the artifact's own origin,
 * which serves the page under the artifact policy with Macro's committed
 * assets at `/__macro/*` and the runtime ahead of every script.
 */
import { readFileSync } from 'node:fs';
import { createServer, type ServerResponse } from 'node:http';
import { fileURLToPath } from 'node:url';

const ASSETS = fileURLToPath(
  new URL(
    '../../../../../../crates/artifacts/src/domain/assets/',
    import.meta.url
  )
);
const PAGES = fileURLToPath(new URL('.', import.meta.url));
const HOST_PORT = Number(process.env.COMPONENTS_BROWSER_PORT ?? 3341);
const CONTENT_PORT = HOST_PORT + 1;

/** A few of the tokens the app sends, enough to tell the themes apart. */
const TOKENS = {
  light: {
    '--color-page': '#f5f5f5',
    '--color-panel': '#fcfcfc',
    '--color-dialog': '#ffffff',
    '--color-ink': '#1a1a1a',
  },
  dark: {
    '--color-page': '#151515',
    '--color-panel': '#1c1c1c',
    '--color-dialog': '#222222',
    '--color-ink': '#f0f0f0',
  },
};

const POLICY = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline' 'unsafe-eval' blob:",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "font-src 'self' data:",
  "connect-src 'self'",
  "frame-src 'none'",
  "object-src 'none'",
  "base-uri 'none'",
  "form-action 'none'",
  `frame-ancestors http://127.0.0.1:${HOST_PORT}`,
  'sandbox allow-scripts allow-same-origin',
].join('; ');

const ASSET_FILES: Record<string, [string, string]> = {
  '/__macro/runtime/1.js': ['runtime-1.js', 'text/javascript; charset=utf-8'],
  '/__macro/styles/1.css': ['styles-1.css', 'text/css; charset=utf-8'],
  '/__macro/components/1.js': [
    'components-1.js',
    'text/javascript; charset=utf-8',
  ],
  '/__macro/fonts/inter-latin-1.woff2': ['inter-latin-1.woff2', 'font/woff2'],
};

/** `COMPONENTS_SCRIPT` names a trial build to serve instead of the committed
 * one (`build.ts --out <file>`). */
function assetPath(name: string) {
  const trial = process.env.COMPONENTS_SCRIPT;
  if (name === 'components-1.js' && trial) return trial;
  return `${ASSETS}${name}`;
}

function send(
  response: ServerResponse,
  status: number,
  headers: Record<string, string>,
  body: string | Buffer
) {
  response.writeHead(status, headers);
  response.end(body);
}

createServer((request, response) => {
  const url = new URL(request.url ?? '/', `http://127.0.0.1:${HOST_PORT}`);
  const page = url.searchParams.get('page') ?? 'page.html';
  send(
    response,
    200,
    { 'content-type': 'text/html; charset=utf-8' },
    `<!doctype html><html><body style="margin:0">
<iframe id="frame" sandbox="allow-scripts allow-same-origin" src="http://localhost:${CONTENT_PORT}/${page}" style="width:100vw;height:100vh;border:0"></iframe>
<script>
const TOKENS = ${JSON.stringify(TOKENS)};
const frame = document.getElementById('frame');
window.setTheme = (theme) => frame.contentWindow.postMessage({ type: 'macro:theme', theme, tokens: TOKENS[theme] }, '*');
frame.addEventListener('load', () => setTheme('light'));
</script></body></html>`
  );
}).listen(HOST_PORT, '127.0.0.1');

createServer((request, response) => {
  const path = new URL(request.url ?? '/', 'http://localhost').pathname;
  const asset = ASSET_FILES[path];
  if (asset) {
    send(
      response,
      200,
      {
        'content-type': asset[1],
        'content-security-policy': "default-src 'none'",
        'x-content-type-options': 'nosniff',
      },
      readFileSync(assetPath(asset[0]))
    );
    return;
  }
  const name = path.slice(1);
  if (!/^[a-z-]+\.html$/.test(name)) {
    send(response, 404, {}, '');
    return;
  }
  const html = readFileSync(`${PAGES}${name}`, 'utf8').replace(
    '<head>',
    '<head><script src="/__macro/runtime/1.js"></script>'
  );
  send(
    response,
    200,
    {
      'content-type': 'text/html; charset=utf-8',
      'content-security-policy': POLICY,
    },
    html
  );
}).listen(CONTENT_PORT, '127.0.0.1');
