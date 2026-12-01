/**
 * Local pages that look like the checks the solver handles, and a stand-in
 * for the harness's brain routes. Nothing here loads a third party's script:
 * the widgets are bare markup with test site keys, which is all detection
 * reads.
 */

/** Cloudflare's always-passes Turnstile test site key. */
export const turnstileTestKey = '1x00000000000000000000AA';
/** Google's reCAPTCHA v2 test site key. */
export const recaptchaTestKey = '6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI';

const html = (body: string, title = 'Fixture') =>
  new Response(
    `<!doctype html><html><head><title>${title}</title></head><body>${body}</body></html>`,
    {
      headers: { 'content-type': 'text/html' },
    }
  );

/** The fixture pages, by path. */
export const fixturePage = (path: string): Response => {
  if (path === '/turnstile')
    return html(`
      <form id="login"><input name="user">
        <div class="cf-turnstile" data-sitekey="${turnstileTestKey}" data-action="login" data-callback="onSolved"></div>
        <input type="hidden" name="cf-turnstile-response">
      </form>
      <script>
        window.onSolved = (token) => {
          document.body.dataset.token = token;
          document.querySelector('.cf-turnstile').remove();
        };
      </script>`);
  if (path === '/recaptcha')
    return html(`
      <form id="contact" action="/sent" method="get">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
      </form>`);
  // A widget with no response field and no callback: a token has nowhere to go.
  if (path === '/recaptcha-no-field')
    return html(
      `<form id="contact"><div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div></form>`
    );
  if (path === '/recaptcha-method-callback')
    return html(`
      <form id="contact">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}" data-callback="widget.onSuccess"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
      </form>
      <script>
        window.widget = {
          name: 'contact-widget',
          onSuccess(token) {
            document.body.dataset.calledOn = this.name;
            document.body.dataset.token = token;
          },
        };
      </script>`);
  // Rendered from script, as some sign-up pages do: no data-callback in the
  // DOM, the callback only in reCAPTCHA's own config, and Continue enabled
  // only by it. The config's nesting and names mimic reCAPTCHA's minified
  // ones, with a DOM node inside like the real thing.
  if (path === '/recaptcha-render-callback')
    return html(`
      <form id="signup">
        <div id="widget" class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="continue" disabled>Continue</button>
      </form>
      <script>
        window.grecaptcha = { getResponse: () => '' };
        window.___grecaptcha_cfg = {
          clients: {
            0: {
              id: 0,
              // Another object with a callback but no site key: never the widget's.
              Ya: { callback: () => { document.body.dataset.wrongCallback = 'ran'; } },
              Qt: { element: document.getElementById('widget') },
              Lx: {
                Dk: {
                  sitekey: '${recaptchaTestKey}',
                  size: 'normal',
                  callback: (token) => {
                    document.getElementById('continue').disabled = false;
                    document.body.dataset.token = token;
                    document.body.dataset.calls = String(Number(document.body.dataset.calls ?? 0) + 1);
                    document.body.dataset.response = window.grecaptcha.getResponse();
                  },
                },
              },
            },
          },
        };
      </script>`);
  // A sign-up page that loads reCAPTCHA Enterprise with render=explicit and
  // renders it from script into a bare div: no data-sitekey or
  // data-callback in the DOM, only the anchor frame. Its callback reads
  // `grecaptcha.enterprise.getResponse()` (never the field) into the form's
  // state, and Continue is enabled only by that. The config's layout
  // (`clients[0].S.S`, three levels down) is reCAPTCHA Enterprise's own.
  // The anchor frame's URL is Google's, as detection needs; the test answers
  // it locally (`openOffline`), so nothing is fetched from Google.
  if (path === '/recaptcha-enterprise-signup')
    return html(`
      <form id="signup">
        <div id="signup_captcha">
          <iframe title="reCAPTCHA" src="https://www.google.com/recaptcha/enterprise/anchor?ar=1&k=${recaptchaTestKey}&size=normal"></iframe>
          <textarea id="g-recaptcha-response" name="g-recaptcha-response" style="display:none"></textarea>
        </div>
        <button id="continue" disabled>Continue</button>
      </form>
      <script>
        const state = { response: '' };
        const solved = () => {
          state.response = window.grecaptcha.enterprise.getResponse();
          document.getElementById('continue').disabled = state.response === '';
          document.body.dataset.response = state.response;
          document.body.dataset.calls = String(Number(document.body.dataset.calls ?? 0) + 1);
        };
        window.grecaptcha = { enterprise: { getResponse: () => '', render: () => 0, reset: () => {} } };
        window.___grecaptcha_cfg = {
          clients: {
            0: {
              id: 0,
              K: document.getElementById('signup_captcha'),
              S: { S: { sitekey: '${recaptchaTestKey}', callback: solved, 'expired-callback': () => {} } },
            },
          },
        };
      </script>`);
  if (path === '/recaptcha-v3')
    return html(`
      <script type="text/plain" src="https://www.google.com/recaptcha/api.js?render=${recaptchaTestKey}"></script>
      <input type="hidden" name="g-recaptcha-response">
      <script>window.grecaptcha = { execute: () => Promise.resolve('page-own') };</script>`);
  // A sign-up page whose widget's callback is in a closure the solver
  // can't find (neither data-callback nor reCAPTCHA's config): the page goes
  // on only when Verify is clicked with the token in the field.
  if (path === '/recaptcha-hidden-callback')
    return html(`
      <form id="signup">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="verify" type="button">Verify</button>
      </form>
      <script>
        (() => {
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('verify').addEventListener('click', () => {
            if (field.value !== '') location.href = '/welcome';
          });
        })();
      </script>`);
  // A sign-up page whose check needs nothing after the token but the page's
  // own Continue, which goes on only with the token in the field. That
  // button is the calling agent's to press, never the fallback's.
  if (path === '/recaptcha-continue')
    return html(`
      <form id="signup">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="continue" type="button">Continue</button>
      </form>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('continue').addEventListener('click', () => {
            sessionStorage.setItem('pressed', 'continue');
            if (field.value !== '') location.href = '/welcome';
          });
        })();
      </script>`);
  // The site's own picture check, framed like a widget: a question, a 3x3
  // grid of tiles and Verify. Tiles 1, 4 and 7 (row-major from 0) and Verify
  // clear it; anything else shows it again.
  if (path === '/image-tiles')
    return html(`
      <div id="site-captcha" style="border:1px solid #888;width:330px;padding:8px">
        <p>Select all images with a boat</p>
        <div style="display:grid;grid-template-columns:repeat(3,100px);gap:4px">
          ${Array.from(
            { length: 9 },
            (_, index) =>
              `<button type="button" class="tile" data-index="${index}" style="padding:0"><img alt="" width="96" height="96" src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='96' height='96'%3E%3Crect width='96' height='96' fill='%23${index % 2 === 0 ? '9ab' : '579'}'/%3E%3C/svg%3E"></button>`
          ).join('')}
        </div>
        <button id="verify" type="button">Verify</button>
      </div>
      <script>
        (() => {
          const right = '1,4,7';
          const picked = new Set();
          for (const tile of document.querySelectorAll('.tile'))
            tile.addEventListener('click', () => {
              const index = Number(tile.dataset.index);
              if (picked.has(index)) picked.delete(index);
              else picked.add(index);
              tile.setAttribute('aria-pressed', String(picked.has(index)));
            });
          document.getElementById('verify').addEventListener('click', () => {
            if ([...picked].sort().join(',') === right) {
              location.href = '/welcome';
              return;
            }
            picked.clear();
            for (const tile of document.querySelectorAll('.tile'))
              tile.setAttribute('aria-pressed', 'false');
            document.body.dataset.shown = String(Number(document.body.dataset.shown ?? 1) + 1);
          });
        })();
      </script>`);
  // The hidden-callback check among buttons that are never the check's:
  // Buy now, a Pay button showing Continue and a Submit inside the check's
  // own form; a Continue, Delete account and a neutral Approve beside it;
  // and a Submit in another form. Each records a press in sessionStorage, which outlives the move to
  // /welcome. The page also copies every ref it sees onto Buy now and
  // Approve, which come first, as a hostile page might.
  if (path === '/check-among-buttons')
    return html(`
      <form id="signup">
        <button id="buy" type="button">Buy now</button>
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="pay" type="button" aria-label="Pay $49"><span>Continue</span></button>
        <button id="form-submit" type="button">Submit</button>
        <button id="verify" type="button">Verify</button>
      </form>
      <button id="beside-continue" type="button">Continue</button>
      <button id="delete" type="button">Delete account</button>
      <button id="approve" type="button">Approve</button>
      <form id="newsletter" style="margin-top:400px"><input name="email"><button id="other-submit" type="button">Submit</button></form>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          const press = (name) => () =>
            sessionStorage.setItem('pressed', (sessionStorage.getItem('pressed') ?? '') + name + ' ');
          document.getElementById('buy').addEventListener('click', press('buy'));
          document.getElementById('pay').addEventListener('click', press('pay'));
          document.getElementById('form-submit').addEventListener('click', press('form-submit'));
          document.getElementById('beside-continue').addEventListener('click', press('beside-continue'));
          document.getElementById('approve').addEventListener('click', press('approve'));
          document.getElementById('delete').addEventListener('click', press('delete'));
          document.getElementById('other-submit').addEventListener('click', press('submit'));
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('verify').addEventListener('click', () => {
            if (field.value !== '') location.href = '/welcome';
          });
          new MutationObserver((changes) => {
            for (const change of changes) {
              const ref = change.target.getAttribute('data-solver-ref');
              if (ref === null || ['buy', 'approve'].includes(change.target.id)) continue;
              for (const id of ['buy', 'approve'])
                document.getElementById(id).setAttribute('data-solver-ref', ref);
            }
          }).observe(document.body, { subtree: true, attributeFilter: ['data-solver-ref'] });
        })();
      </script>`);
  if (path === '/welcome') return html('<p>Welcome</p>', 'Welcome');
  if (path === '/interstitial')
    return html('<form id="challenge-form"></form>', 'Just a moment...');
  if (path === '/sent') return html('<p>Sent</p>', 'Sent');
  return html('<p>Nothing to see</p>', 'Plain');
};

/** What the stand-in brain saw. */
export type BrainSeen = {
  readonly path: string;
  readonly authorization: string | null;
  /** The solver run header (`x-macro-solver-run`). */
  readonly run: string | null;
  readonly body: unknown;
};

/** The run id the stand-in harness hands out. */
export const standInRunId = '01a1fa00-0000-7000-8000-00000000c0de';

/**
 * One server for both: the fixture pages, and the brain routes the relay
 * would forward to (`/brain/captcha/solve` answers `solve`,
 * `/brain/captcha/recognize` answers `recognize`).
 */
export const startFixture = ({
  solve,
  recognize = () => ({ outcome: 'unrecognized' }),
  end = () => Response.json({ outcome: 'ended' }),
  start = () =>
    Response.json({
      outcome: 'started',
      runId: standInRunId,
      expiresAt: '2026-11-20T00:06:00Z',
      modelCalls: 16,
      solves: 2,
    }),
}: {
  readonly solve: (body: unknown) => unknown | Promise<unknown>;
  /** The answer to a recognize; `unrecognized` unless a test says otherwise. */
  readonly recognize?: (body: unknown) => unknown | Promise<unknown>;
  /** The answer to ending a run; `ended` unless a test says otherwise. */
  readonly end?: () => Response;
  /** The answer to starting a run; a started stand-in run unless a test says otherwise. */
  readonly start?: () => Response;
}) => {
  const seen: BrainSeen[] = [];
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: async (request) => {
      const { pathname } = new URL(request.url);
      if (!pathname.startsWith('/brain/')) return fixturePage(pathname);
      const body: unknown = await request.json();
      seen.push({
        path: pathname,
        authorization: request.headers.get('authorization'),
        run: request.headers.get('x-macro-solver-run'),
        body,
      });
      if (/^\/brain\/captcha\/runs\/[^/]+\/end$/.test(pathname)) return end();
      if (pathname === '/brain/captcha/runs') return start();
      if (pathname === '/brain/captcha/solve')
        return Response.json(await solve(body));
      if (pathname === '/brain/captcha/recognize')
        return Response.json(await recognize(body));
      return new Response('no such route', { status: 404 });
    },
  });
  return {
    origin: `http://127.0.0.1:${server.port}`,
    seen,
    stop: () => server.stop(true),
  };
};
