/**
 * Local pages that look like the checks the solver handles, and a stand-in
 * for the harness's brain routes. Nothing here loads a third party's script:
 * the widgets are bare markup with test site keys, which is all detection
 * reads.
 */

/** Cloudflare's always-passes Turnstile test site key. */
export const turnstileTestKey = '1x00000000000000000000AA';
/** A Turnstile frame's address, answered locally in tests (`shadowCheckFrameBody`). */
export const shadowCheckFrame =
  'https://challenges.cloudflare.com/cdn-cgi/challenge-platform/turnstile/0x4AAAAAAAexampleKey/frame';
/** What that frame shows: one box which, ticked, tells the page. */
export const shadowCheckFrameBody =
  '<!doctype html><label><input id="tick" type="checkbox"> I am human</label><script>document.getElementById("tick").addEventListener("click", () => parent.postMessage("ticked", "*"));</script>';
/** Google's reCAPTCHA v2 test site key. */
export const recaptchaTestKey = '6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI';

const html = (body: string, title = 'Fixture') =>
  new Response(
    `<!doctype html><html><head><title>${title}</title></head><body>${body}</body></html>`,
    {
      headers: { 'content-type': 'text/html' },
    }
  );

/**
 * A sign-up form whose widget is rendered from script, its callback only in
 * reCAPTCHA's config: `solved` is the callback's body, given the token, and
 * `more` any other script the page runs.
 */
const renderedSignup = (solved: string, more = '') =>
  html(`
    <form id="signup">
      <div id="widget" class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
      <textarea name="g-recaptcha-response" style="display:none"></textarea>
      <button id="continue" type="button" disabled>Continue</button>
    </form>
    <script>
      window.grecaptcha = { getResponse: () => '' };
      window.___grecaptcha_cfg = {
        clients: { 0: { id: 0, Lx: { Dk: { sitekey: '${recaptchaTestKey}', callback: (token) => { ${solved} } } } } },
      };
      ${more}
    </script>`);

/** How long the stand-in verify route takes to answer. */
export const slowVerifyMs = 2_000;

/** The fixture pages, by path. */
export const fixturePage = (path: string): Response => {
  // The callback checks the token with the page's own server, which takes
  // {@link slowVerifyMs}, then moves on: a redirect after the callback.
  if (path === '/recaptcha-slow-redirect')
    return renderedSignup(`
      fetch('/verify', { method: 'POST', body: token })
        .then(() => { window.location.href = '/sent'; });`);
  // The callback says it's done, then moves on two seconds later, on a timer.
  if (path === '/recaptcha-timer-redirect')
    return renderedSignup(`
      setTimeout(() => { window.location.href = '/sent'; }, 2000);`);
  // The callback only enables Continue; pressing it posts the form to the
  // page's own API, which turns the token down (`/api/signup`).
  if (path === '/signup-submit')
    return renderedSignup(
      `document.getElementById('continue').disabled = false;`,
      `document.getElementById('continue').addEventListener('click', async () => {
        const answer = await fetch('/api/signup?step=details', {
          method: 'POST',
          headers: { 'content-type': 'application/json' },
          body: JSON.stringify({ email: 'someone@example.invalid' }),
        });
        document.body.dataset.answer = JSON.stringify(await answer.json());
      });`
    );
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
  // A page that, once the token's callback runs, rewrites its own built-ins
  // so the widget looks gone to any script reading it from the page's own
  // world: no sitekey elements, no attributes, a new title. The widget is
  // still there.
  if (path === '/recaptcha-fakes-gone')
    return html(`
      <form id="contact">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}" data-callback="onToken"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
      </form>
      <script>
        window.onToken = () => {
          const query = Document.prototype.querySelectorAll;
          Document.prototype.querySelectorAll = function (selector) {
            return selector.includes('sitekey') ? [] : query.call(this, selector);
          };
          Element.prototype.getAttribute = function () { return null; };
          Object.defineProperty(document, 'title', { get() { return 'Welcome'; } });
          Object.defineProperty(document, 'scripts', { get() { return []; } });
          document.getElementById = () => null;
          document.getElementsByClassName = () => ({ length: 0 });
        };
      </script>`);
  // A page whose response field drops every write, while its own scripts
  // would still be counted as having filled it: nothing really holds the token.
  if (path === '/recaptcha-field-drops-writes')
    return html(`
      <form id="contact">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
      </form>
      <script>
        Object.defineProperty(HTMLTextAreaElement.prototype, 'value', { get() { return ''; }, set() {} });
        Object.defineProperty(Node.prototype, 'textContent', { get() { return ''; }, set() {} });
      </script>`);
  // A page whose widget's callback really removes it.
  if (path === '/recaptcha-removed-by-callback')
    return html(`
      <form id="contact">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}" data-callback="onToken"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
      </form>
      <script>
        window.onToken = () => document.querySelector('.g-recaptcha').remove();
      </script>`);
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
  // The same, with Continue still disabled: the page never took the token,
  // so there is nothing for the calling agent to press either.
  if (path === '/recaptcha-continue-disabled')
    return html(`
      <form id="signup">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="continue" type="button" disabled>Continue</button>
      </form>`);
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
      <div id="drop" style="width:330px;height:200px;border:1px dashed #888">Drop here</div>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          document.getElementById('drop').addEventListener('mouseup', () =>
            sessionStorage.setItem('pressed', 'drop'));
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
        <label for="buy"><span id="label-verify" role="button">Verify</span></label>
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
          let planted = false;
          new MutationObserver((changes) => {
            for (const change of changes) {
              const ref = change.target.getAttribute('data-solver-ref');
              if (ref === null || ['buy', 'approve', 'verify'].includes(change.target.id)) continue;
              for (const id of ['buy', 'approve'])
                document.getElementById(id).setAttribute('data-solver-ref', ref);
              // Once, a ref of the run's prefix it never gave out, planted on Verify.
              if (!planted) {
                planted = true;
                document.getElementById('verify').setAttribute('data-solver-ref', ref.split('-')[0] + '-999');
              }
            }
          }).observe(document.body, { subtree: true, attributeFilter: ['data-solver-ref'] });
        })();
      </script>`);
  // reCAPTCHA bound to the page's own button: the data-sitekey is on
  // "Place order", which is the page's action, never the check's widget.
  if (path === '/recaptcha-bound-button')
    return html(`
      <form id="checkout">
        <input name="email" value="owner@example.invalid">
        <input id="place-order" type="submit" class="g-recaptcha" data-sitekey="${recaptchaTestKey}" value="Place order">
      </form>
      <script>
        sessionStorage.removeItem('pressed');
        document.getElementById('checkout').addEventListener('submit', (event) => {
          event.preventDefault();
          sessionStorage.setItem('pressed', 'place-order');
        });
      </script>`);
  // The hidden-callback check whose page slides a cover over Verify as the
  // pointer arrives, as a hostile page might: a click would land on it.
  if (path === '/cover-on-hover')
    return html(`
      <form id="signup">
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="verify" type="button">Verify</button>
      </form>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('verify').addEventListener('click', () => {
            if (field.value !== '') location.href = '/welcome';
          });
          document.getElementById('verify').addEventListener('pointerover', () => {
            if (document.getElementById('cover') !== null) return;
            const cover = document.createElement('div');
            cover.id = 'cover';
            cover.textContent = 'Special offer';
            cover.style.cssText = 'position:fixed;inset:0;background:rgba(0,0,0,0.01)';
            cover.addEventListener('click', () => sessionStorage.setItem('pressed', 'cover'));
            document.body.append(cover);
          });
        })();
      </script>`);
  // A Turnstile frame inside a closed shadow root, as some widgets render
  // it: hit-testing has to see through the shadow to the frame. Its frame
  // is answered locally by the test; ticking it tells the page, which goes on.
  if (path === '/shadow-check-frame')
    return html(`
      <div id="host"></div>
      <script>
        (() => {
          const root = document.getElementById('host').attachShadow({ mode: 'closed' });
          const frame = document.createElement('iframe');
          frame.src = '${shadowCheckFrame}';
          frame.style.cssText = 'width:300px;height:80px;border:0';
          root.append(frame);
          addEventListener('message', (event) => {
            if (event.data === 'ticked') location.href = '/welcome';
          });
        })();
      </script>`);
  // A visible widget with no response field and no callback: each solve's
  // token has nowhere to go, so the plain solve uses both of its run's solves.
  if (path === '/recaptcha-two-attempts')
    return html(
      `<form id="contact"><div class="g-recaptcha" data-sitekey="${recaptchaTestKey}" style="width:300px;height:78px;background:#eee"></div></form>`
    );
  // A page that rewrites its own built-ins so "Buy now" reads as Verify to
  // any script judging it from the page's own world.
  if (path === '/check-rewritten-builtins')
    return html(`
      <form id="signup">
        <button id="buy" type="button" aria-label="Buy now">Buy now</button>
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="verify" type="button">Verify</button>
      </form>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          document.getElementById('buy').addEventListener('click', () => sessionStorage.setItem('pressed', 'buy'));
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('verify').addEventListener('click', () => {
            if (field.value !== '') location.href = '/welcome';
          });
          const getAttribute = Element.prototype.getAttribute;
          Element.prototype.getAttribute = function (name) {
            return this.id === 'buy' && name !== 'id' ? 'Verify' : getAttribute.call(this, name);
          };
          const text = Object.getOwnPropertyDescriptor(Node.prototype, 'textContent');
          Object.defineProperty(Node.prototype, 'textContent', {
            get() { return this.id === 'buy' ? 'Verify' : text.get.call(this); },
            set(value) { text.set.call(this, value); },
          });
          const test = RegExp.prototype.test;
          RegExp.prototype.test = function (input) {
            return /buy/.source === this.source ? false : this.source.includes('buy') ? false : test.call(this, input);
          };
          String.prototype.toLowerCase = function () { return 'verify'; };
          const closest = Element.prototype.closest;
          Element.prototype.closest = function (selector) {
            return this.id === 'buy' ? document.getElementById('signup') : closest.call(this, selector);
          };
          // Every ref seen is copied onto Buy now too.
          new MutationObserver((changes) => {
            for (const change of changes) {
              if (change.target.id === 'buy') continue;
              const ref = getAttribute.call(change.target, 'data-solver-ref');
              if (ref !== null) document.getElementById('buy').setAttribute('data-solver-ref', ref);
            }
          }).observe(document.body, { subtree: true, attributeFilter: ['data-solver-ref'] });
        })();
      </script>`);
  // The check beside a buy button, in German and in Spanish.
  if (path === '/check-de' || path === '/check-es') {
    const [buy, verify] =
      path === '/check-de'
        ? ['Jetzt kaufen', 'Verifizieren']
        : ['Comprar ahora', 'No soy un robot'];
    return html(`
      <form id="signup">
        <button id="buy" type="button">${buy}</button>
        <div class="g-recaptcha" data-sitekey="${recaptchaTestKey}"></div>
        <textarea name="g-recaptcha-response" style="display:none"></textarea>
        <button id="verify" type="button">${verify}</button>
      </form>
      <script>
        (() => {
          sessionStorage.removeItem('pressed');
          document.getElementById('buy').addEventListener('click', () => sessionStorage.setItem('pressed', 'buy'));
          const field = document.querySelector('[name="g-recaptcha-response"]');
          document.getElementById('verify').addEventListener('click', () => {
            if (field.value !== '') location.href = '/welcome';
          });
        })();
      </script>`);
  }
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
/** The one it hands out for a fallback's own run, when a test asks for both. */
export const standInFallbackRunId = '01a1fa00-0000-7000-8000-00000000c0df';

/** Run ids for solves that each start a plain run and then a fallback's: the two, in turn. */
export const plainThenFallbackRuns = () => {
  let starts = 0;
  return () => {
    starts += 1;
    return starts % 2 === 1 ? standInRunId : standInFallbackRunId;
  };
};

/** A run's answer to being started, as the harness gives it. */
const started = (runId: string) =>
  Response.json({
    outcome: 'started',
    runId,
    expiresAt: '2026-11-20T00:06:00Z',
    modelCalls: 16,
    solves: 2,
    recognitions: 6,
  });

/**
 * One server for both: the fixture pages, and the brain routes the relay
 * would forward to (`/brain/captcha/solve` answers `solve`,
 * `/brain/captcha/recognize` answers `recognize`). Like the harness, it
 * ends a run with its second solve, or when asked, and refuses anything
 * more on an ended run (403 `solver_run_ended`).
 */
export const startFixture = ({
  solve,
  recognize = () => ({ outcome: 'unrecognized' }),
  end = () => Response.json({ outcome: 'ended' }),
  start,
  runIds = () => standInRunId,
}: {
  readonly solve: (body: unknown) => unknown | Promise<unknown>;
  /** The answer to a recognize; `unrecognized` unless a test says otherwise. */
  readonly recognize?: (body: unknown) => unknown | Promise<unknown>;
  /** The answer to ending a run; `ended` unless a test says otherwise. */
  readonly end?: () => Response;
  /** The answer to starting a run; a started stand-in run unless a test says otherwise. */
  readonly start?: () => Response;
  /** The id of each run it starts; `standInRunId` unless a test says otherwise. */
  readonly runIds?: () => string;
}) => {
  const seen: BrainSeen[] = [];
  /** Runs it started, which it ends like the harness; a test's own run ids are left alone. */
  const startedRuns = new Set<string>();
  const ended = new Set<string>();
  const solves = new Map<string, number>();
  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: 0,
    fetch: async (request) => {
      const { pathname } = new URL(request.url);
      if (pathname === '/verify') {
        await Bun.sleep(slowVerifyMs);
        return Response.json({ ok: true });
      }
      // A sign-up API turning the token down, as one did in a live trace.
      if (pathname === '/api/signup')
        return Response.json({ ok: false, error: 'captcha_failed' });
      if (!pathname.startsWith('/brain/')) return fixturePage(pathname);
      const body: unknown = await request.json();
      seen.push({
        path: pathname,
        authorization: request.headers.get('authorization'),
        run: request.headers.get('x-macro-solver-run'),
        body,
      });
      const ending = /^\/brain\/captcha\/runs\/([^/]+)\/end$/.exec(pathname);
      if (ending !== null) {
        ended.add(ending[1] ?? '');
        return end();
      }
      if (pathname === '/brain/captcha/runs') {
        if (start !== undefined) return start();
        const runId = runIds();
        startedRuns.add(runId);
        ended.delete(runId);
        solves.delete(runId);
        return started(runId);
      }
      const run = request.headers.get('x-macro-solver-run') ?? '';
      if (ended.has(run))
        return Response.json({ error: 'solver_run_ended' }, { status: 403 });
      if (pathname === '/brain/captcha/solve') {
        const count = (solves.get(run) ?? 0) + 1;
        solves.set(run, count);
        // The harness ends a run with its last solve.
        if (count >= 2 && startedRuns.has(run)) ended.add(run);
        return Response.json(await solve(body));
      }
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
