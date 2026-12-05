/**
 * The presentation editor's keyboard shortcuts: PowerPoint's documented
 * ones ("Keyboard shortcuts in PowerPoint"), with Cmd for Ctrl on macOS.
 * One table: the app's hotkey system registers it, and the editor's own
 * listener runs it where that system is off (touch devices with a keyboard).
 */

import type { ValidHotkey } from '@core/hotkey/types';

export type PptxShortcutId =
  | 'newSlide'
  | 'duplicateSlide'
  | 'nextSlide'
  | 'previousSlide'
  | 'moveSlideUp'
  | 'moveSlideDown'
  | 'moveSlideToStart'
  | 'moveSlideToEnd'
  | 'save'
  | 'saveAs'
  | 'print'
  | 'undo'
  | 'redo'
  | 'find'
  | 'replace'
  | 'link'
  | 'comment'
  | 'equation'
  | 'spelling'
  | 'present'
  | 'presentFromCurrent'
  | 'presenterView'
  | 'zoomIn'
  | 'zoomOut'
  | 'zoomFit'
  | 'guides'
  | 'gridlines'
  | 'selectionPane'
  | 'formatPane'
  | 'formatBackground'
  | 'selectAll'
  | 'duplicate'
  | 'group'
  | 'ungroup'
  | 'bringForward'
  | 'sendBackward'
  | 'rotateRight'
  | 'rotateLeft'
  | 'nudgeLeft'
  | 'nudgeRight'
  | 'nudgeUp'
  | 'nudgeDown'
  | 'nudgeFarLeft'
  | 'nudgeFarRight'
  | 'nudgeFarUp'
  | 'nudgeFarDown'
  | 'growWidth'
  | 'shrinkWidth'
  | 'growHeight'
  | 'shrinkHeight'
  | 'nextPlaceholder'
  | 'copyFormat'
  | 'pasteFormat'
  | 'bold'
  | 'italic'
  | 'underline'
  | 'subscript'
  | 'superscript'
  | 'clearFormatting'
  | 'changeCase'
  | 'fontBox'
  | 'growFont'
  | 'shrinkFont'
  | 'growFontOnePoint'
  | 'shrinkFontOnePoint'
  | 'alignLeft'
  | 'alignCenter'
  | 'alignRight'
  | 'justify'
  | 'promoteParagraph'
  | 'demoteParagraph';

export type PptxShortcutSection =
  | 'Slides and files'
  | 'Objects'
  | 'Text'
  | 'View and review';

export interface PptxShortcut {
  id: PptxShortcutId;
  keys: ValidHotkey[];
  section: PptxShortcutSection;
  /** What it does, for the app's shortcut sheet and the docs table. */
  description: string;
}

/**
 * Combinations the browser keeps for itself (new window or tab, close,
 * quit, switching tabs): a page never sees them, so none is bound.
 */
export const BROWSER_RESERVED: readonly ValidHotkey[] = [
  'cmd+n',
  'shift+cmd+n',
  'cmd+t',
  'shift+cmd+t',
  'cmd+w',
  'shift+cmd+w',
  'cmd+q',
  'ctrl+tab',
  'ctrl+shift+tab',
  'cmd+1',
  'cmd+2',
  'cmd+3',
  'cmd+4',
  'cmd+5',
  'cmd+6',
  'cmd+7',
  'cmd+8',
  'cmd+9',
];

/**
 * The table. `mac` picks keys that differ: Control+Space clears character
 * formatting on a Mac, where Cmd+Space is Spotlight.
 */
export function pptxShortcuts(mac: boolean): PptxShortcut[] {
  const slides = 'Slides and files' as const;
  const objects = 'Objects' as const;
  const text = 'Text' as const;
  const view = 'View and review' as const;
  return [
    {
      id: 'newSlide',
      keys: ['cmd+m'],
      section: slides,
      description: 'New slide',
    },
    {
      id: 'duplicateSlide',
      keys: ['shift+cmd+d'],
      section: slides,
      description: 'Duplicate slide',
    },
    {
      id: 'nextSlide',
      keys: ['pagedown'],
      section: slides,
      description: 'Next slide',
    },
    {
      id: 'previousSlide',
      keys: ['pageup'],
      section: slides,
      description: 'Previous slide',
    },
    {
      id: 'moveSlideUp',
      keys: ['cmd+arrowup'],
      section: slides,
      description: 'Move slide up (nothing selected)',
    },
    {
      id: 'moveSlideDown',
      keys: ['cmd+arrowdown'],
      section: slides,
      description: 'Move slide down (nothing selected)',
    },
    {
      id: 'moveSlideToStart',
      keys: ['shift+cmd+arrowup'],
      section: slides,
      description: 'Move slide to the beginning (nothing selected)',
    },
    {
      id: 'moveSlideToEnd',
      keys: ['shift+cmd+arrowdown'],
      section: slides,
      description: 'Move slide to the end (nothing selected)',
    },
    { id: 'save', keys: ['cmd+s'], section: slides, description: 'Save' },
    {
      id: 'saveAs',
      keys: ['shift+cmd+s'],
      section: slides,
      description: 'Save a copy (download)',
    },
    { id: 'print', keys: ['cmd+p'], section: slides, description: 'Print' },
    { id: 'undo', keys: ['cmd+z'], section: slides, description: 'Undo' },
    {
      id: 'redo',
      keys: ['cmd+y', 'shift+cmd+z'],
      section: slides,
      description: 'Redo',
    },
    { id: 'find', keys: ['cmd+f'], section: slides, description: 'Find' },
    {
      id: 'replace',
      keys: ['cmd+h', 'shift+cmd+h'],
      section: slides,
      description: 'Replace',
    },
    {
      id: 'present',
      keys: ['f5'],
      section: view,
      description: 'Slide show from the beginning',
    },
    {
      id: 'presentFromCurrent',
      keys: ['shift+f5'],
      section: view,
      description: 'Slide show from the current slide',
    },
    {
      id: 'presenterView',
      keys: ['opt+f5'],
      section: view,
      description: 'Presenter View',
    },
    {
      id: 'zoomIn',
      keys: ['cmd+=', 'shift+cmd+='],
      section: view,
      description: 'Zoom in (nothing selected)',
    },
    { id: 'zoomOut', keys: ['cmd+-'], section: view, description: 'Zoom out' },
    {
      id: 'zoomFit',
      keys: ['opt+cmd+o', 'cmd+0'],
      section: view,
      description: 'Fit slide to window',
    },
    {
      id: 'guides',
      keys: ['opt+f9'],
      section: view,
      description: 'Show guides',
    },
    {
      id: 'gridlines',
      keys: ['shift+f9'],
      section: view,
      description: 'Show gridlines',
    },
    {
      id: 'selectionPane',
      keys: ['opt+f10'],
      section: view,
      description: 'Selection Pane',
    },
    { id: 'spelling', keys: ['f7'], section: view, description: 'Spelling' },
    {
      id: 'comment',
      keys: ['opt+cmd+m'],
      section: view,
      description: 'New comment',
    },
    {
      id: 'link',
      keys: ['cmd+k'],
      section: objects,
      description: 'Insert link',
    },
    {
      id: 'equation',
      keys: ['opt+='],
      section: objects,
      description: 'Insert equation',
    },
    {
      id: 'formatPane',
      keys: ['shift+cmd+1'],
      section: objects,
      description: 'Format the selected object',
    },
    {
      id: 'formatBackground',
      keys: ['shift+cmd+2'],
      section: objects,
      description: 'Format the slide background',
    },
    {
      id: 'selectAll',
      keys: ['cmd+a'],
      section: objects,
      description: 'Select all objects, or all text while typing',
    },
    {
      id: 'duplicate',
      keys: ['cmd+d'],
      section: objects,
      description: 'Duplicate',
    },
    { id: 'group', keys: ['cmd+g'], section: objects, description: 'Group' },
    {
      id: 'ungroup',
      keys: ['shift+cmd+g'],
      section: objects,
      description: 'Ungroup',
    },
    {
      id: 'bringForward',
      keys: ['shift+cmd+]'],
      section: objects,
      description: 'Bring forward',
    },
    {
      id: 'sendBackward',
      keys: ['shift+cmd+['],
      section: objects,
      description: 'Send backward',
    },
    {
      id: 'rotateRight',
      keys: ['opt+arrowright'],
      section: objects,
      description: 'Rotate 15° clockwise',
    },
    {
      id: 'rotateLeft',
      keys: ['opt+arrowleft'],
      section: objects,
      description: 'Rotate 15° counterclockwise',
    },
    {
      id: 'nudgeLeft',
      keys: ['cmd+arrowleft'],
      section: objects,
      description: 'Nudge left half a point',
    },
    {
      id: 'nudgeRight',
      keys: ['cmd+arrowright'],
      section: objects,
      description: 'Nudge right half a point',
    },
    {
      id: 'nudgeUp',
      keys: ['cmd+arrowup'],
      section: objects,
      description: 'Nudge up half a point',
    },
    {
      id: 'nudgeDown',
      keys: ['cmd+arrowdown'],
      section: objects,
      description: 'Nudge down half a point',
    },
    {
      id: 'nudgeFarLeft',
      keys: ['shift+cmd+arrowleft'],
      section: objects,
      description: 'Nudge left 10 points',
    },
    {
      id: 'nudgeFarRight',
      keys: ['shift+cmd+arrowright'],
      section: objects,
      description: 'Nudge right 10 points',
    },
    {
      id: 'nudgeFarUp',
      keys: ['shift+cmd+arrowup'],
      section: objects,
      description: 'Nudge up 10 points',
    },
    {
      id: 'nudgeFarDown',
      keys: ['shift+cmd+arrowdown'],
      section: objects,
      description: 'Nudge down 10 points',
    },
    {
      id: 'growWidth',
      keys: ['shift+arrowright'],
      section: objects,
      description: 'Make 1 point wider',
    },
    {
      id: 'shrinkWidth',
      keys: ['shift+arrowleft'],
      section: objects,
      description: 'Make 1 point narrower',
    },
    {
      id: 'growHeight',
      keys: ['shift+arrowup'],
      section: objects,
      description: 'Make 1 point taller',
    },
    {
      id: 'shrinkHeight',
      keys: ['shift+arrowdown'],
      section: objects,
      description: 'Make 1 point shorter',
    },
    {
      id: 'nextPlaceholder',
      keys: ['cmd+enter'],
      section: objects,
      description: 'Next title or body placeholder',
    },
    {
      id: 'copyFormat',
      keys: ['shift+cmd+c'],
      section: objects,
      description: 'Copy formatting',
    },
    {
      id: 'pasteFormat',
      keys: ['shift+cmd+v'],
      section: objects,
      description: 'Paste formatting',
    },
    { id: 'bold', keys: ['cmd+b'], section: text, description: 'Bold' },
    { id: 'italic', keys: ['cmd+i'], section: text, description: 'Italic' },
    {
      id: 'underline',
      keys: ['cmd+u'],
      section: text,
      description: 'Underline',
    },
    {
      id: 'subscript',
      keys: ['cmd+='],
      section: text,
      description: 'Subscript',
    },
    {
      id: 'superscript',
      keys: ['shift+cmd+='],
      section: text,
      description: 'Superscript',
    },
    {
      id: 'clearFormatting',
      keys: [mac ? 'ctrl+space' : 'cmd+space'],
      section: text,
      description: 'Clear character formatting',
    },
    {
      id: 'changeCase',
      keys: ['shift+f3'],
      section: text,
      description: 'Change case',
    },
    {
      id: 'fontBox',
      keys: ['shift+cmd+f'],
      section: text,
      description: 'Choose a font',
    },
    {
      id: 'growFont',
      keys: ['shift+cmd+.'],
      section: text,
      description: 'Increase font size',
    },
    {
      id: 'shrinkFont',
      keys: ['shift+cmd+,'],
      section: text,
      description: 'Decrease font size',
    },
    {
      id: 'growFontOnePoint',
      keys: ['cmd+]'],
      section: text,
      description: 'Increase font size by 1 point',
    },
    {
      id: 'shrinkFontOnePoint',
      keys: ['cmd+['],
      section: text,
      description: 'Decrease font size by 1 point',
    },
    {
      id: 'alignLeft',
      keys: ['cmd+l'],
      section: text,
      description: 'Align left',
    },
    {
      id: 'alignCenter',
      keys: ['cmd+e'],
      section: text,
      description: 'Center',
    },
    {
      id: 'alignRight',
      keys: ['cmd+r'],
      section: text,
      description: 'Align right',
    },
    { id: 'justify', keys: ['cmd+j'], section: text, description: 'Justify' },
    {
      id: 'promoteParagraph',
      keys: ['opt+shift+arrowleft'],
      section: text,
      description: 'Promote paragraph (while typing)',
    },
    {
      id: 'demoteParagraph',
      keys: ['opt+shift+arrowright'],
      section: text,
      description: 'Demote paragraph (while typing)',
    },
  ];
}

/**
 * Shift+F3's next case: lowercase, then UPPERCASE, then Sentence case, and
 * round again; mixed text goes to lowercase first.
 */
export function nextCase(text: string): string {
  const lower = text.toLowerCase();
  const upper = text.toUpperCase();
  if (lower === upper) return text;
  if (text === lower) return upper;
  if (text === upper)
    return lower.replace(
      /(^\s*|[.!?]\s+)(\p{L})/gu,
      (_, gap: string, letter: string) => `${gap}${letter.toUpperCase()}`
    );
  return lower;
}
