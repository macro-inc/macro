// Macro's frame document for an artifact. The app embeds this document; it
// embeds the artifact's page and relays messages between the two. Its own
// Content-Security-Policy lets its frame load only this artifact's origin, so
// the page cannot navigate itself anywhere else, and the page's sandbox
// leaves it no popups, forms, downloads or navigation of this document.
(() => {
  'use strict';

  const documentId = location.pathname.split('/')[1] || '';
  const pageOrigin = location.origin.replace('://frame.', `://${documentId}.`);
  const params = new URLSearchParams(location.search);

  let pageUrl;
  try {
    pageUrl = new URL(decodeURIComponent(location.hash.slice(1)));
  } catch {
    return;
  }
  if (pageUrl.origin !== pageOrigin) return;
  // Keep the token out of this document's URL once it is read.
  history.replaceState(null, '', location.pathname + location.search);

  const theme = params.get('theme');
  if (theme === 'light' || theme === 'dark') pageUrl.searchParams.set('theme', theme);

  document.documentElement.style.cssText = 'height:100%;margin:0;';
  document.body.style.cssText = 'height:100%;margin:0;overflow:hidden;';

  const frame = document.createElement('iframe');
  // Keep in step with `PAGE_SANDBOX` in `src/domain/policy.rs`.
  frame.setAttribute('sandbox', 'allow-scripts allow-same-origin');
  frame.setAttribute('referrerpolicy', 'no-referrer');
  frame.setAttribute('allow', '');
  frame.title = 'Artifact';
  frame.style.cssText = 'display:block;width:100%;height:100%;border:0;';
  frame.src = pageUrl.href;
  document.body.append(frame);
  // The app focuses this document when the person presents the page; pass
  // focus on, so the page takes their keys (a slide's arrows) at once.
  window.addEventListener('focus', () => frame.focus());

  // The app's origin is learned from its first message: only Macro's app
  // origins may embed this document (frame-ancestors).
  let appOrigin = null;
  const pending = [];

  function toApp(message) {
    if (appOrigin === null) {
      pending.push(message);
      return;
    }
    window.parent.postMessage(message, appOrigin);
  }

  function toPage(message) {
    frame.contentWindow?.postMessage(message, pageOrigin);
  }

  window.addEventListener('message', (event) => {
    const data = event.data;
    if (event.source === window.parent) {
      if (appOrigin === null) {
        appOrigin = event.origin;
        for (const message of pending.splice(0)) window.parent.postMessage(message, appOrigin);
      }
      if (event.origin !== appOrigin || !data || typeof data.type !== 'string') return;
      if (data.type === 'macro:frame:token') toPage({ type: 'macro:token', token: data.token });
      if (data.type === 'macro:frame:theme') {
        toPage({ type: 'macro:theme', theme: data.theme, tokens: data.tokens });
      }
      // Runtime 2: the app's answers and the viewer's details for the page.
      if (data.type === 'macro:frame:relay') toPage(data.message);
      return;
    }
    if (event.source === frame.contentWindow && event.origin === pageOrigin) {
      // A click or key press in the page also activates this document (user
      // activation reaches every ancestor), and nothing in the app does: so
      // whether this document is active now says whether the person, not
      // the page's own timer, started the request. The page cannot set it.
      const gesture = navigator.userActivation?.isActive === true;
      toApp({ type: 'macro:frame:page', message: data, gesture });
    }
  });
})();
