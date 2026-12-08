import { isHTMLElement } from 'lexical';

/** Visible fallback for email clients that do not render ARIA checkboxes. */
export function emailCheckboxText(checked: boolean): string {
  return checked ? '☑ ' : '☐ ';
}

function checklistItems(root: ParentNode): Element[] {
  const items: Element[] = [];
  for (const list of root.querySelectorAll('ul')) {
    // linkedom preserves Lexical's mixed-case attribute; browsers lowercase it.
    const type =
      list.getAttribute('__lexicalListType') ??
      list.getAttribute('__lexicallisttype');
    if (type !== 'check') continue;
    for (const item of list.children) {
      if (item.tagName === 'LI') items.push(item);
    }
  }
  return items;
}

/** Add email-only markers without changing editor or clipboard node exports. */
export function addChecklistMarkers(root: ParentNode): void {
  for (const item of checklistItems(root)) {
    const checked = item.getAttribute('aria-checked');
    if (checked !== 'true' && checked !== 'false') continue;
    if (item.querySelector(':scope > span[data-email-checkbox]')) continue;

    const marker = item.ownerDocument.createElement('span');
    marker.setAttribute(
      'data-email-checkbox',
      checked === 'true' ? 'checked' : 'unchecked'
    );
    marker.textContent = emailCheckboxText(checked === 'true');
    item.insertBefore(marker, item.firstChild);
    const list = item.parentElement;
    if (isHTMLElement(list)) list.style.listStyleType = 'none';
  }
}

/** Restore state lost by the authored sanitizer, then remove export-only text. */
export function removeChecklistMarkers(root: ParentNode): void {
  for (const item of checklistItems(root)) {
    const marker = item.querySelector(':scope > span[data-email-checkbox]');
    const state = marker?.getAttribute('data-email-checkbox');
    if (state !== 'checked' && state !== 'unchecked') continue;
    item.setAttribute('aria-checked', state === 'checked' ? 'true' : 'false');
    marker?.remove();
  }
}
