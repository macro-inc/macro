/**
 * Names a control with a native title only while its text is out of sight:
 * hidden by a narrow container's CSS, or cut short by an ellipsis. A control
 * that shows all of its words never repeats them.
 */
export function titleWhileTextHidden(
  target: HTMLElement,
  text: HTMLElement | null | undefined,
  title: string
) {
  if (text && (text.offsetWidth <= 1 || text.scrollWidth > text.clientWidth))
    target.title = title;
  else target.removeAttribute('title');
}
