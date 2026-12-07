import { lineBreaksToSpaces } from './event-form-model';

const LINE_BREAK = /[\n\v\f\r\u0085\u2028\u2029]/;

/**
 * Keeps a title field on one line as text goes in. The line break Return or
 * Shift+Return would add is refused, and text typed or pasted with line
 * breaks goes in at the caret with them as spaces; normalizing the field's
 * whole value instead would send the caret to its end. Returns whether it
 * refused a Return.
 */
export function keepTitleOnOneLine(
  event: InputEvent & { currentTarget: HTMLTextAreaElement }
): boolean {
  if (event.isComposing) return false;
  if (
    event.inputType === 'insertLineBreak' ||
    event.inputType === 'insertParagraph'
  ) {
    event.preventDefault();
    return true;
  }
  // A drop goes where the pointer let go, which the field doesn't say here;
  // the save puts what it brings on one line.
  if (
    !event.inputType.startsWith('insert') ||
    event.inputType === 'insertFromDrop'
  )
    return false;
  const text = event.data ?? event.dataTransfer?.getData('text/plain');
  if (!text || !LINE_BREAK.test(text)) return false;
  event.preventDefault();
  const field = event.currentTarget;
  field.setRangeText(
    lineBreaksToSpaces(text),
    field.selectionStart,
    field.selectionEnd,
    'end'
  );
  field.dispatchEvent(
    new InputEvent('input', { bubbles: true, inputType: event.inputType })
  );
  return false;
}
