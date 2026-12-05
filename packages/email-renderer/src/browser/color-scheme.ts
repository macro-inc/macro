import { applyColorScheme, type ColorScheme } from '../core/css';
import {
  type HtmlTree,
  hasLayoutTable as hasTreeLayoutTable,
} from '../core/signature';
import type { ThemeColorParams } from './colors';

const DOM_TREE: HtmlTree<Node> = {
  children: (node) => node.childNodes,
  tag: (node) =>
    node.nodeType === Node.ELEMENT_NODE
      ? (node as Element).localName
      : undefined,
  text: (node) =>
    node.nodeType === Node.TEXT_NODE ? (node.nodeValue ?? '') : undefined,
  attr: (node, name) =>
    node.nodeType === Node.ELEMENT_NODE
      ? (node as Element).getAttribute(name)
      : undefined,
};

/**
 * Apply the sender's `prefers-color-scheme` rules in `root`'s style sheets for
 * the app theme, not the OS, and decide how to color the body. Returns whether
 * to adapt colors to the theme; false means the white panel.
 *
 * In a dark theme, an email whose dark rules paint a background is shown in
 * that dark design (adapted for contrast) instead of on the white panel. The
 * white panel is a light canvas, so it gets the sender's light rules.
 */
export function applySenderColorScheme(
  root: ParentNode,
  theme: ThemeColorParams,
  adaptColors: boolean
): boolean {
  const sheets = Array.from(root.querySelectorAll('style'), (sheet) => ({
    sheet,
    css: sheet.textContent ?? '',
  }));
  const apply = (scheme: ColorScheme) => {
    let darkBackground = false;
    for (const { sheet, css } of sheets) {
      const applied = applyColorScheme(
        css,
        scheme,
        (query) => matchMedia(query).matches
      );
      sheet.textContent = applied.css;
      darkBackground ||= applied.darkBackground;
    }
    return darkBackground;
  };
  if (theme.inkL <= theme.panelL) {
    apply('light');
    return adaptColors;
  }
  if (apply('dark')) return true;
  if (!adaptColors) apply('light');
  return adaptColors;
}

/**
 * True when a table lays out the email, so it shows as designed on the white
 * panel. Signatures laid out as tables don't count (see `core/signature`).
 */
export function hasLayoutTable(root: ParentNode & Node): boolean {
  return hasTreeLayoutTable(DOM_TREE, root);
}
