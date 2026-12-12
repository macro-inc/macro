/** Shadow-root containment shared with the email rendering snapshot harness.
 *
 * Images already cap at the pane. Long signature lines wrap instead of
 * overflowing the pane. Quote nesting indents left only. GitHub
 * review mail uses one unwrapped `<pre>` line; wrap like Gmail. Leave
 * designed tables alone so newsletters stay at native type and scroll.
 *
 * A reflowed body (`data-macro-reflow`, set by the renderer on hosts that opt
 * in) is wider than its host at its native size. It keeps the sender's type
 * size and fits by dropping fixed table widths and minimum widths, capping
 * every box at its container, padding included, and wrapping no-wrap text.
 * Words break only at the box edge, so table columns keep room for a whole
 * price or label; links break anywhere, since long URLs and addresses would
 * otherwise set a cell's width.
 * Percentage-width tables (`data-macro-fluid`) are kept, and a sender's
 * pixel or percentage `max-width` (`data-macro-own-max`, its value in
 * `--macro-own-max`) still applies, capped at the container; images, quotes
 * and code keep the caps above, as on desktop. An image left without a
 * source (the sanitizer drops schemes it does not allow, such as `data:`)
 * shows only its alt text, so it shrinks to that text instead of holding its
 * frame open. `white-space` repeats the wrap for WebKit before
 * `text-wrap-mode` (Safari 17.4). An image the host made a button keeps a
 * focus ring the sender's styles can't remove, drawn inside the image because
 * the body clips anything past its edge.
 */
export const EMAIL_BODY_CONTAINMENT_CSS = [
  'img{display: var(--macro-email-img-display, initial); max-width: 100% !important; height: auto !important;}',
  'img[role="button"]:focus-visible{outline:2px solid Highlight!important;outline-offset:-2px!important;}',
  '.macro-email-signature{max-width:100%;overflow-x:auto;overflow-wrap:anywhere;}',
  'blockquote{margin-block:0.75em!important;margin-inline-start:1.5em!important;margin-inline-end:0!important;max-width:100%!important;box-sizing:border-box;}',
  'pre,code{white-space:pre-wrap!important;overflow-wrap:anywhere;word-break:break-word;max-width:100%!important;box-sizing:border-box;}',
  '[data-macro-reflow],[data-macro-reflow] *{min-width:0!important;text-wrap-mode:wrap!important;overflow-wrap:break-word!important;}',
  '[data-macro-reflow],[data-macro-reflow] :not([data-macro-own-max]){max-width:100%!important;}',
  '[data-macro-reflow] [data-macro-own-max]:not(img,blockquote,pre,code){max-width:min(var(--macro-own-max),100%)!important;}',
  '[data-macro-reflow] :not(td,th){box-sizing:border-box!important;}',
  '[data-macro-reflow] a{overflow-wrap:anywhere!important;}',
  '[data-macro-reflow] :is([nowrap],[style*="white-space:nowrap" i],[style*="white-space: nowrap" i]){white-space:normal!important;}',
  '[data-macro-reflow] table:not([data-macro-fluid]){width:auto!important;}',
  '[data-macro-reflow] img:is(:not([src]),[src=""]){width:auto!important;height:auto!important;}',
].join('');
