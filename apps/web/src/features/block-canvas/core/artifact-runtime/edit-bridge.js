/*
 * Runs inside an artifact's sandboxed frame while someone edits it, before any
 * of the artifact's own scripts. It lets the person pick an element, retype
 * text in place and see style changes at once; the host writes every change
 * into the artifact's source. An element is named by where it sits in the
 * source, so the host can find it there.
 *
 * Messages to the host carry a token the artifact's own scripts cannot read,
 * so they cannot pose as the person editing: the script leaves the page before
 * they run, and it answers only to what the person and the host do.
 */
((host, token, kind) => {
  // biome-ignore lint/suspicious/noRedundantUseStrict: inlined as a classic script, which is not strict by default
  'use strict';
  document.currentScript?.remove();

  const REPORTED_STYLES = [
    'font-family',
    'font-weight',
    'font-size',
    'font-style',
    'line-height',
    'letter-spacing',
    'color',
    'text-align',
    'text-decoration-line',
    'width',
    'height',
    'padding-top',
    'padding-right',
    'padding-bottom',
    'padding-left',
    'margin-top',
    'margin-right',
    'margin-bottom',
    'margin-left',
    'background-color',
    'opacity',
    'border-top-left-radius',
    'border-top-width',
    'border-top-style',
    'border-top-color',
    'position',
    'left',
    'top',
    'display',
    'object-fit',
  ];

  // Elements whose words can be retyped in place.
  const TEXT_TAGS = new Set(
    'a b blockquote button cite code dd div dt em figcaption h1 h2 h3 h4 h5 h6 i label li p pre q s small span strong sub sup td th u'.split(
      ' '
    )
  );

  const send = (message) =>
    host.postMessage({ macroEdit: token, ...message }, '*');

  // A slide's or page's elements carry where their source has them; one the
  // artifact's own scripts added has no mark.
  const STAMP = 'data-macro-at';
  const STAMP_PATH = /^(0|[1-9]\d*)(\.(0|[1-9]\d*))*$/;
  // Each mark belongs to the element the parser made from the source. A copy
  // a script makes carries the same mark, but is another element: the
  // parser's are taken as it inserts them, in order, so each is seen before
  // anything can copy it, and a mark goes to the first element seen with it.
  const placed = new Map();
  const marks = new WeakMap();
  function hold(element, stamp) {
    placed.set(stamp, element);
    marks.set(element, stamp);
  }
  function taken(records) {
    for (const record of records)
      for (const node of record.addedNodes) {
        if (!(node instanceof Element)) continue;
        const stamp = node.getAttribute(STAMP);
        if (stamp && STAMP_PATH.test(stamp) && !placed.has(stamp))
          hold(node, stamp);
      }
  }
  let parsing = null;
  if (kind !== 'component') {
    parsing = new MutationObserver(taken);
    parsing.observe(document, { subtree: true, childList: true });
    document.addEventListener(
      'DOMContentLoaded',
      () => {
        taken(parsing.takeRecords());
        parsing.disconnect();
        parsing = null;
      },
      { once: true }
    );
  }
  /**
   * The source place an element's mark names. A mark the artifact wrote
   * itself names none, and neither does one a script copied.
   */
  function stampOf(element) {
    if (parsing) taken(parsing.takeRecords());
    const stamp = marks.get(element);
    return stamp !== undefined && placed.get(stamp) === element
      ? stamp.split('.').map(Number)
      : null;
  }
  function restamp(element, path) {
    Array.prototype.forEach.call(element.children, (child, index) => {
      const at = [...path, index];
      child.setAttribute(STAMP, at.join('.'));
      hold(child, at.join('.'));
      restamp(child, at);
    });
  }

  let selected = null;
  // Whether the person has picked anything on this page. The host picks again
  // what it holds picked once a page has loaded, for a page that loaded again
  // and forgot it; a pick the person made here is newer than that.
  let personPicked = false;
  let editing = null;
  let editingBefore = '';
  // Whether anything but the person's typing changed the text being typed
  // into, such as a script's timer: its words must not reach the source.
  let editingScripted = false;
  const scriptWatch = new MutationObserver(() => {
    editingScripted = true;
  });
  // The person's typing, pastes and formatting all end in a trusted input
  // event: what they changed is taken here, before the watch hears of it.
  window.addEventListener(
    'input',
    (event) => {
      if (editing && event.isTrusted) scriptWatch.takeRecords();
    },
    true
  );

  // Outlines live under <html>, outside the body the source describes.
  function outline(color, width) {
    const box = document.createElement('div');
    box.setAttribute('data-macro-edit-overlay', '');
    box.style.cssText = `position:fixed;pointer-events:none;z-index:2147483647;box-sizing:border-box;border:${width}px solid ${color};display:none;`;
    document.documentElement.append(box);
    return box;
  }
  const hoverBox = outline('rgba(59,130,246,0.55)', 1);
  const selectBox = outline('rgb(59,130,246)', 2);

  const style = document.createElement('style');
  style.textContent =
    '[contenteditable]{outline:none;cursor:text;caret-color:auto}html.macro-editing *{cursor:default}';
  document.documentElement.append(style);
  document.documentElement.classList.add('macro-editing');

  function place(box, element) {
    if (!element?.isConnected) {
      box.style.display = 'none';
      return;
    }
    const rect = element.getBoundingClientRect();
    box.style.display = 'block';
    box.style.left = `${rect.left}px`;
    box.style.top = `${rect.top}px`;
    box.style.width = `${rect.width}px`;
    box.style.height = `${rect.height}px`;
  }

  const root = () =>
    kind === 'slide'
      ? document.querySelector('body > section')
      : kind === 'page'
        ? document.body
        : null;

  /** What a press on this node picks: a whole picture, a whole drawn element. */
  function candidate(node) {
    let element = node instanceof Element ? node : node?.parentElement;
    if (!element || element.closest('[data-macro-edit-overlay]')) return null;

    const drawing = element.closest('x-icon, x-connector, x-shape');
    if (drawing) element = drawing;
    while (element.parentElement && element.parentElement.closest('svg'))
      element = element.parentElement;

    if (kind === 'component') {
      return element.closest('[data-dc-path]');
    }

    const container = root();
    if (!container?.contains(element))
      return kind === 'slide' ? container : null;
    return element;
  }

  /** Where an element sits in the source, and whether it is an import's use. */
  function locate(element) {
    if (kind !== 'component') {
      // An element a script added stands for the nearest one the source has.
      const container = root();
      if (!container) return null;
      let node = element;
      while (node && node !== container && !stampOf(node))
        node = node.parentElement;
      if (node === container)
        return { path: [], element: node, imported: false };
      if (!node || !container.contains(node)) return null;
      return { path: stampOf(node), element: node, imported: false };
    }

    // An element drawn by an imported component stands for that import's
    // use in the artboard's own file, whose elements carry no file name.
    let node = element;
    let imported = false;
    while (node.hasAttribute('data-dc-file')) {
      const top = node.closest('[data-dc-import]');
      if (!top) return null;
      imported = true;
      node = top;
      if (!top.parentElement?.closest('[data-dc-file]')) break;
      node = top.parentElement.closest('[data-dc-file]');
    }
    const stamp = imported
      ? node.getAttribute('data-dc-import')
      : node.getAttribute('data-dc-path');
    if (stamp === null) return null;
    return { path: stamp.split('/').map(Number), element: node, imported };
  }

  const matching = (path, imported) => {
    if (kind !== 'component') {
      const container = root();
      if (!container) return [];
      if (!path.length) return [container];
      if (parsing) taken(parsing.takeRecords());
      // The source's own element, never a copy, wherever it now sits, and
      // only while it still holds that place: typing can renumber it.
      const stamp = path.join('.');
      const element = placed.get(stamp);
      return element &&
        marks.get(element) === stamp &&
        container.contains(element)
        ? [element]
        : [];
    }
    const name = imported ? 'data-dc-import' : 'data-dc-path';
    return Array.from(
      document.querySelectorAll(
        `[${name}="${path.join('/')}"]:not([data-dc-file])`
      )
    );
  };

  function editable(element, imported) {
    if (imported || !TEXT_TAGS.has(element.localName)) return false;
    if (element.hasAttribute('data-dc-bound')) return false;
    // Text holding what a script added or copied would write that into the
    // source.
    if (
      element.querySelector('[data-dc-bound], sc-for, img, svg, x-icon, table')
    )
      return false;
    if (kind === 'component') return true;
    if (!stampOf(element)) return false;
    for (const inner of element.querySelectorAll('*'))
      if (!stampOf(inner)) return false;
    return true;
  }

  function report(target) {
    const computed = getComputedStyle(target.element);
    const styles = {};
    for (const name of REPORTED_STYLES)
      styles[name] = computed.getPropertyValue(name);
    const rect = target.element.getBoundingClientRect();
    send({
      select: {
        path: target.path,
        imported: target.imported,
        tag: target.element.localName,
        editable: editable(target.element, target.imported),
        rect: {
          x: rect.left,
          y: rect.top,
          width: rect.width,
          height: rect.height,
        },
        styles,
      },
    });
  }

  function select(target) {
    if (editing) finishText();
    selected = target;
    place(selectBox, target?.element);
    if (target) report(target);
    else send({ select: null });
  }

  function startText(target) {
    if (!editable(target.element, target.imported)) return;
    editing = target;
    editingBefore = target.element.innerHTML;
    editingScripted = false;
    target.element.setAttribute('contenteditable', 'true');
    scriptWatch.observe(target.element, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
    });
    target.element.focus();
    hoverBox.style.display = 'none';
    send({ editingText: true });
  }

  function finishText() {
    const target = editing;
    if (!target) return;
    editing = null;
    if (scriptWatch.takeRecords().length) editingScripted = true;
    scriptWatch.disconnect();
    target.element.removeAttribute('contenteditable');
    window.getSelection()?.removeAllRanges();
    send({ editingText: false });
    if (target.element.innerHTML !== editingBefore) {
      send({
        content: {
          path: target.path,
          tag: target.element.localName,
          html: target.element.innerHTML,
          // What it showed before, for the editor to check against its source.
          before: editingBefore,
          scripted: editingScripted,
        },
      });
      // What it now holds is what its source will: its places are new.
      if (kind !== 'component') restamp(target.element, target.path);
    }
    place(selectBox, target.element);
  }

  // Editing presses never reach the artifact: links don't open, buttons don't act.
  const swallow = (event) => {
    if (editing && editing.element.contains(event.target)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  for (const type of [
    'pointerdown',
    'mousedown',
    'pointerup',
    'mouseup',
    'auxclick',
    'submit',
  ])
    window.addEventListener(type, swallow, true);

  window.addEventListener(
    'click',
    (event) => {
      if (editing?.element.contains(event.target)) return;
      swallow(event);
      if (!event.isTrusted) return;
      personPicked = true;
      const element = candidate(event.target);
      select(element ? locate(element) : null);
    },
    true
  );

  window.addEventListener(
    'dblclick',
    (event) => {
      if (editing?.element.contains(event.target)) return;
      swallow(event);
      if (!event.isTrusted) return;
      personPicked = true;
      const element = candidate(event.target);
      const target = element ? locate(element) : null;
      if (!target) return;
      select(target);
      startText(target);
      // The caret goes where the person pressed, not at the start.
      const caret = document.caretRangeFromPoint?.(
        event.clientX,
        event.clientY
      );
      if (caret) {
        const range = window.getSelection();
        range?.removeAllRanges();
        range?.addRange(caret);
      }
    },
    true
  );

  window.addEventListener(
    'pointermove',
    (event) => {
      if (editing || !event.isTrusted) return;
      const element = candidate(event.target);
      const target = element ? locate(element) : null;
      place(
        hoverBox,
        target && target.element !== selected?.element ? target.element : null
      );
    },
    true
  );
  document.addEventListener('pointerleave', () => place(hoverBox, null));

  window.addEventListener(
    'keydown',
    (event) => {
      if (!event.isTrusted) return;
      if (editing) {
        if (event.key === 'Escape') {
          event.preventDefault();
          finishText();
        }
        event.stopImmediatePropagation();
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === 'Enter' && selected) startText(selected);
      else if (event.key === 'Escape' && selected) select(null);
      else
        send({
          key: {
            key: event.key,
            meta: event.metaKey || event.ctrlKey,
            shift: event.shiftKey,
            alt: event.altKey,
          },
        });
    },
    true
  );
  window.addEventListener('focusout', (event) => {
    if (editing && event.target === editing.element) finishText();
  });

  const follow = () => {
    place(selectBox, selected?.element);
    if (selected) report(selected);
  };
  window.addEventListener('resize', follow);
  // A page taller than its frame scrolls under the outline: once a frame.
  let followQueued = false;
  window.addEventListener(
    'scroll',
    () => {
      if (followQueued || !selected) return;
      followQueued = true;
      requestAnimationFrame(() => {
        followQueued = false;
        follow();
      });
    },
    { capture: true, passive: true }
  );
  // A web font that lands later moves the picked element.
  document.fonts?.addEventListener('loadingdone', follow);

  window.addEventListener('message', (event) => {
    // The artifact can dispatch a message event naming the host as its source.
    if (!event.isTrusted || event.source !== host || !event.data) return;
    const command = event.data.macroEditCommand;
    if (!command || typeof command !== 'object') return;

    if (command.select !== undefined) {
      const path = command.select?.path;
      const element = Array.isArray(path)
        ? matching(path, !!command.select.imported)[0]
        : null;
      // The page can finish loading after the person picked, or started
      // typing: what they did stands.
      if (!(path && personPicked))
        select(
          element
            ? { path, element, imported: !!command.select.imported }
            : null
        );
    } else if (command.style && selected && !selected.imported) {
      const { property, value } = command.style;
      // A slide's or page's element is the one picked; a component's path
      // names each place its logic repeats it.
      const previewed =
        kind === 'component'
          ? matching(selected.path, false)
          : [selected.element];
      for (const element of previewed) {
        if (value === null) element.style.removeProperty(property);
        else element.style.setProperty(property, value);
      }
      // The person's own style, not a script's, even on text being typed.
      if (editing) scriptWatch.takeRecords();
      follow();
    } else if (command.format && editing) {
      document.execCommand(command.format, false, command.value);
      scriptWatch.takeRecords();
    } else if (command.edit && selected) {
      startText(selected);
    }
  });

  addEventListener('load', () => send({ ready: true }));
})(parent, __MACRO_EDIT_TOKEN__, __MACRO_EDIT_KIND__);
