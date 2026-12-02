/**
 * What happens in the agent's browser between its steps: a dialog opens, a
 * tab opens or closes, a download ends. Typed as the runtime's computer
 * events (`computer.browser.*`, the names the computer area uses for every
 * change to the agent's computer), and each read as one line from a `.md`
 * beside it.
 */
import { fill } from '../../prompt/fill.ts';
import dialogText from './event-dialog.md' with { type: 'text' };
import canceledText from './event-download-canceled.md' with { type: 'text' };
import failedText from './event-download-failed.md' with { type: 'text' };
import savedText from './event-download-saved.md' with { type: 'text' };
import loadingText from './event-loading.md' with { type: 'text' };
import closedText from './event-tab-closed.md' with { type: 'text' };
import openedText from './event-tab-opened.md' with { type: 'text' };

export type BrowserEvent =
  | {
      readonly name: 'computer.browser.dialog';
      /** alert, confirm, prompt or beforeunload. */
      readonly type: string;
    }
  | {
      readonly name: 'computer.browser.tab';
      readonly change: 'opened' | 'closed';
      /** Empty while a new tab is still loading. */
      readonly url: string;
    }
  | {
      readonly name: 'computer.browser.download';
      readonly change: 'saved' | 'canceled' | 'failed';
      readonly file: string;
      /** Where a saved download is. */
      readonly path?: string;
    };

/** One event as the agent reads it. */
export const eventLine = (event: BrowserEvent): string => {
  if (event.name === 'computer.browser.dialog')
    return fill(dialogText, { type: event.type });
  if (event.name === 'computer.browser.tab')
    return event.change === 'opened'
      ? fill(openedText, {
          url: event.url === '' ? fill(loadingText) : event.url,
        })
      : fill(closedText, { url: event.url });
  if (event.name === 'computer.browser.download') {
    if (event.change === 'saved' && event.path !== undefined)
      return fill(savedText, { path: event.path });
    return fill(event.change === 'canceled' ? canceledText : failedText, {
      file: event.file,
    });
  }
  // A new kind of event doesn't type-check until it reads as something.
  const unread: never = event;
  return unread;
};
