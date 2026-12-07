import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { UI_ATTRIBUTE } from '../core/markers';
import { componentTokens, themeBridge } from './theme';

/**
 * What the elements share on the page: Macro's stylesheet for them, the
 * viewer's light or dark theme, and the root that menus, tooltips and dialogs
 * portal into. Everything here is created once, on the first element.
 */

/** Light or dark, as the artifact runtime marks the page. */
function readLight() {
  return document.documentElement.dataset.macroTheme !== 'dark';
}

const [light, setLight] = createSignal(readLight());
let started = false;

const LAYER_ORDER =
  '@layer macro-defaults, macro-tokens, macro, macro-components;';
let portalRoot: HTMLElement | undefined;

function start(stylesheet: string) {
  started = true;

  const style = document.createElement('style');
  style.dataset.macroComponents = '';
  // First in the page, naming the runtime's cascade layers before its own:
  // `macro-components` then ranks above Macro's page stylesheet (`macro`)
  // and below every layer and rule the page writes, whatever order the
  // runtime's tokens and the page's styles arrive in.
  style.textContent = `${LAYER_ORDER}${stylesheet}`;
  const head = document.head ?? document.documentElement;
  head.insertBefore(style, head.firstChild);

  const bridge = document.createElement('style');
  bridge.dataset.macroComponentsTheme = '';
  style.after(bridge);
  const tokens = componentTokens(stylesheet);
  const follow = () => {
    setLight(readLight());
    const next = themeBridge(tokens);
    if (bridge.textContent !== next) bridge.textContent = next;
  };
  follow();
  // The runtime marks the theme on the root and rewrites its token style in
  // `<head>`; the page's own styles may set tokens too.
  const observer = new MutationObserver(follow);
  observer.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ['data-macro-theme', 'style', 'class'],
  });
  observer.observe(head, {
    childList: true,
    subtree: true,
    characterData: true,
  });
}

/** Mark a root the way the app marks its document: theme and touch. */
function markRoot(root: HTMLElement) {
  createEffect(() => {
    root.dataset.themeLight = String(light());
  });
  createEffect(() => {
    root.dataset.touchDevice = String(isTouchDevice());
  });
}

let stylesheetText = '';

/** The stylesheet the bundle carries, set once by its entry. */
export function setStylesheet(text: string) {
  stylesheetText = text;
}

/** Called under an element's reactive owner when it renders. */
export function joinElement(host: HTMLElement) {
  if (!started) start(stylesheetText);
  markRoot(host);
}

/**
 * Where portaled content mounts: one element at the end of `<body>`, marked
 * like a host, so Macro's styles reach menus and dialogs without reaching
 * anything else the page puts in `<body>`.
 */
export function portalMount(): HTMLElement {
  if (portalRoot?.isConnected) return portalRoot;
  const root = document.createElement('div');
  root.setAttribute(UI_ATTRIBUTE, '');
  root.dataset.macroPortals = '';
  document.body.append(root);
  portalRoot = root;
  createRoot(() => markRoot(root));
  return root;
}
