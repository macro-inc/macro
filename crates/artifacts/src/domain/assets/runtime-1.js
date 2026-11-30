// Macro artifact runtime, contract 1. The serving edge puts this script ahead
// of every script in an artifact's HTML. It defines `window.macro` and talks
// only to its parent, Macro's frame document, which relays to the app.
(() => {
  'use strict';
  if (window.macro) return;

  const TOKEN_PATH = /^\/t\/[^/]+\//;
  const TOKEN = /^[A-Za-z0-9_.-]+$/;
  const themeListeners = new Set();
  const initial = new URLSearchParams(location.search).get('theme');
  let theme = initial === 'dark' ? 'dark' : 'light';

  function applyTheme(next) {
    theme = next;
    document.documentElement.dataset.macroTheme = next;
    document.documentElement.style.colorScheme = next;
    for (const listener of themeListeners) listener(next);
  }

  // The content token rides in the page's path. When the frame renews it,
  // rewrite the document URL in place so every relative URL the page
  // resolves from now on carries the new token, without a reload.
  function renewToken(token) {
    if (typeof token !== 'string' || !TOKEN.test(token)) return;
    if (!TOKEN_PATH.test(location.pathname)) return;
    const path = location.pathname.replace(TOKEN_PATH, `/t/${token}/`);
    history.replaceState(history.state, '', path + location.search + location.hash);
  }

  window.addEventListener('message', (event) => {
    if (event.source !== window.parent) return;
    const data = event.data;
    if (!data || typeof data.type !== 'string') return;
    if (data.type === 'macro:token') renewToken(data.token);
    if (data.type === 'macro:theme' && (data.theme === 'light' || data.theme === 'dark')) {
      applyTheme(data.theme);
    }
  });

  Object.defineProperty(window, 'macro', {
    value: Object.freeze({
      runtime: '1',
      get theme() {
        return theme;
      },
      onThemeChange(listener) {
        themeListeners.add(listener);
        return () => themeListeners.delete(listener);
      },
    }),
    writable: false,
    configurable: false,
  });

  applyTheme(theme);
  // The parent is Macro's frame document: only it may embed this page.
  window.parent.postMessage({ type: 'macro:ready', runtime: '1' }, '*');
})();
