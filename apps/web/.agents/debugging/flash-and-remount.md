# Flash and remount

Read when a view flashes, goes blank for a frame, or seems to rebuild after an interaction.

A screenshot can't tell a repaint from a remount, and automated tabs often run with `document.visibilityState === 'hidden'`, where `requestAnimationFrame` never fires.

## Record what the DOM did

- **DO** tag the nodes of the suspect subtree and record every mutation that adds or removes them.
- **DON'T** judge a flash from screenshots or from `requestAnimationFrame` timing in an automated tab.
- **DO** narrow `SELECTOR` to the subtree in question (`.fc` for the calendar grid) so the log stays readable.
- **DO** install the recorder before triggering the interaction, then read `window.__inst.log`.

```js
window.__inst = { log: [], seq: 0 };
const I = window.__inst;
const SELECTOR = '<replace-with-subtree-selector>';
const tag = (el) => (el.dataset.instId ||= String(++I.seq));
const idsIn = (nodes) =>
  [...nodes]
    .filter((n) => n.nodeType === 1)
    .flatMap((el) => (el.matches(SELECTOR) ? [el] : [...el.querySelectorAll(SELECTOR)]))
    .map(tag);
const snap = () => [...document.querySelectorAll(SELECTOR)].map(tag).join(',');
I.last = snap();
new MutationObserver((records) => {
  const removed = records.flatMap((r) => idsIn(r.removedNodes));
  const added = records.flatMap((r) => idsIn(r.addedNodes));
  const s = snap();
  if (s !== I.last || removed.length || added.length) {
    I.log.push({ t: Math.round(performance.now()), from: I.last, to: s, removed, added });
    I.last = s;
  }
}).observe(document.body, { childList: true, subtree: true });
```

## Read the log

| Log shows | Meaning |
| --- | --- |
| The same ids in `removed` and `added`, or `'1,2,3' → '' → '1,2,3'` | Existing nodes were detached and re-attached, as `<Suspense>` or portal reparenting does. |
| Fresh ids in `added` | A true remount: the component was disposed and built again. |
| An empty log | The subtree stayed mounted; the flash is a repaint or a style change. |

- **DO** repeat the interaction quickly a few times: a once-per-session cold-cache settle doesn't recur, a bug does.
- **DO** use the `t` timestamps to line entries up with network requests and traces.
- **DO**, for a remount, find what rebuilt the owner: a changed `remountKey`, a keyed `<Show>`, or a `<Suspense>` that a new query read suspended.
