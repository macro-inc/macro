/*
 * Runs inside a design component's sandboxed frame, before the component's
 * markup. The host writes each component file as a
 * `<template data-dc-template="Name">` and a `__dc.define("Name", factory)`
 * call, then calls `__dc.mount("Name")` for the one to show.
 *
 * A template is plain markup with `{{ holes }}`, `<sc-if>`, `<sc-for>` and
 * `<dc-import>`. The frame forbids eval, so a template is never turned into
 * code: each render walks the template's nodes and reads holes as property
 * lookups. Every render reuses the nodes of the last one, so focus, typed
 * text and scroll positions stay put.
 */
(() => {
  // biome-ignore lint/suspicious/noRedundantUseStrict: inlined as a classic script, which is not strict by default
  'use strict';

  const MAX_IMPORT_DEPTH = 20;
  const XLINK_NAMESPACE = 'http://www.w3.org/1999/xlink';

  const HOLE = /\{\{([\s\S]*?)\}\}/g;
  const NUMBER = /^-?(\d+\.?\d*|\.\d+)$/;
  const QUOTED = /^'[^']*'$|^"[^"]*"$/;
  const DOTTED_PATH = /^[A-Za-z_$][\w$]*(\.[\w$]+)*$/;
  const EVENT_ATTRIBUTE = /^on./i;
  const WEB_LINK = /^https?:\/\//i;

  // A relative path to another artboard: no scheme, no host.
  const ARTBOARD_LINK = /^(?![a-z][a-z0-9+.-]*:|\/\/)[^?#]*\.dc\.html$/i;

  // The parser lowercases attribute names in a template, so the React
  // spellings arrive as `classname` and `htmlfor`.
  const ATTRIBUTE_ALIASES = new Map([
    ['classname', 'class'],
    ['htmlfor', 'for'],
  ]);

  // React event names that differ from the browser's. React's focus and blur
  // handlers also hear the element's children, which only these two do.
  const EVENT_ALIASES = new Map([
    ['doubleclick', 'dblclick'],
    ['focus', 'focusin'],
    ['blur', 'focusout'],
  ]);

  // Set as properties, because the attribute only gives the starting value.
  const PROPERTY_ATTRIBUTES = new Set(
    'value checked selected disabled'.split(' ')
  );

  // Style properties whose numbers are not lengths.
  const UNITLESS_STYLES = new Set(
    (
      'animationIterationCount aspectRatio columnCount fillOpacity flex ' +
      'flexGrow flexShrink fontWeight gridColumn gridRow lineHeight opacity ' +
      'order orphans scale strokeOpacity tabSize widows zIndex zoom'
    ).split(' ')
  );

  // Component name -> logic class, from define().
  const definitions = new Map();

  // Component name -> template content, once it has been prepared.
  const templates = new Map();

  // Template element -> its source path, such as "1/2/0".
  const pathOf = new WeakMap();

  // Rendered node -> the template node it came from and what was applied.
  const metaOf = new WeakMap();

  // Logic instance -> the record of where it is mounted.
  const recordOf = new WeakMap();

  // Template string -> its literal parts and holes.
  const parsedStrings = new Map();

  const reported = new Set();
  const dirtyRecords = new Set();
  let flushScheduled = false;

  // Refs and lifecycle calls wait here until the page shows the new render.
  let afterRender = [];

  function reportOnce(message) {
    if (reported.has(message)) return;

    reported.add(message);
    console.error(`[dc] ${message}`);
  }

  /** Run component code so that an exception stops only that call. */
  function safely(run) {
    try {
      run();
    } catch (error) {
      console.error('[dc]', error);
    }
  }

  // ---- Holes ----

  function parseExpression(source) {
    if (source === 'true') return { value: true };
    if (source === 'false') return { value: false };
    if (source === 'null') return { value: null };
    if (NUMBER.test(source)) return { value: Number(source) };
    if (QUOTED.test(source)) return { value: source.slice(1, -1) };
    if (DOTTED_PATH.test(source)) return { path: source.split('.') };

    // Anything richer would need eval, so it reads as nothing.
    return { value: undefined };
  }

  /** Split a template string into its literal parts and its holes. */
  function parseString(text) {
    const known = parsedStrings.get(text);
    if (known) return known;

    const parts = [];
    let end = 0;

    for (const match of text.matchAll(HOLE)) {
      if (match.index > end) parts.push(text.slice(end, match.index));
      parts.push(parseExpression(match[1].trim()));
      end = match.index + match[0].length;
    }
    if (end < text.length) parts.push(text.slice(end));

    // A lone hole passes its value through as it is, so an attribute can
    // carry an object or a function. Space around it does not count.
    const holes = parts.filter((part) => typeof part !== 'string');
    const isLoneHole =
      holes.length === 1 &&
      parts.every((part) => part === holes[0] || part.trim() === '');

    const parsed = {
      parts,
      hasHoles: holes.length > 0,
      loneHole: isLoneHole ? holes[0] : null,
    };
    parsedStrings.set(text, parsed);
    return parsed;
  }

  /** Look a hole up in the loop variables, innermost first, then the values. */
  function resolve(scope, expression) {
    const path = expression.path;
    if (!path) return expression.value;

    let frame = scope;
    while (frame.outer && !(path[0] in frame.vars)) frame = frame.outer;

    let value = frame.vars[path[0]];
    for (let index = 1; index < path.length; index++) {
      if (value == null) return undefined;
      value = value[path[index]];
    }
    return value;
  }

  const textOf = (value) =>
    value == null || typeof value === 'boolean' ? '' : String(value);

  const attributeTextOf = (value) => (value == null ? '' : String(value));

  function joinParts(scope, parts, toText) {
    let text = '';

    for (const part of parts) {
      text += typeof part === 'string' ? part : toText(resolve(scope, part));
    }
    return text;
  }

  /** An attribute's value: the literal, a lone hole's value, or the filled-in string. */
  function readValue(scope, text) {
    const parsed = parseString(text);
    if (!parsed.hasHoles) return text;
    if (parsed.loneHole) return resolve(scope, parsed.loneHole);

    return joinParts(scope, parsed.parts, attributeTextOf);
  }

  function readAttribute(scope, source, name) {
    const text = source.getAttribute(name);
    return text === null ? undefined : readValue(scope, text);
  }

  // ---- Components ----

  class DCLogic {
    constructor(props) {
      this.props = props || {};
      this.state = {};
    }

    setState(partial, callback) {
      queueUpdate(this, partial, callback);
    }

    forceUpdate(callback) {
      queueUpdate(this, null, callback);
    }

    renderVals() {
      return {};
    }

    componentDidMount() {}
    componentDidUpdate() {}
    componentWillUnmount() {}
  }

  function define(name, factory) {
    try {
      const Logic = factory(DCLogic);
      if (typeof Logic !== 'function') {
        throw new TypeError('the logic script did not produce a class');
      }

      definitions.set(name, Logic);
    } catch (error) {
      // The template still renders, with every hole empty.
      console.error(`[dc] ${name}: the logic failed to load`, error);
      definitions.set(name, DCLogic);
    }
  }

  /** Number every element by its position among its parent's elements. */
  function indexPaths(parent, prefix) {
    let index = 0;

    for (const child of parent.children) {
      const path = `${prefix}${index}`;
      pathOf.set(child, path);
      indexPaths(child, `${path}/`);
      index++;
    }
  }

  /** Move a template's fonts and styles to the head, each distinct one once. */
  function hoistHelmets(template) {
    const headItems = template.querySelectorAll(
      'helmet > link, helmet > style'
    );

    for (const item of headItems) {
      const html = item.outerHTML;
      const isPresent = Array.from(document.head.children).some(
        (existing) => existing.outerHTML === html
      );

      if (!isPresent) document.head.append(document.importNode(item, true));
    }
  }

  function findComponent(name) {
    let template = templates.get(name);

    if (!template) {
      const selector = `template[data-dc-template="${CSS.escape(name)}"]`;
      const element = document.querySelector(selector);
      if (!element) {
        reportOnce(`no component named "${name}"`);
        return null;
      }

      // Styles go in before the component's first render, so it never
      // paints unstyled.
      template = element.content;
      indexPaths(template, '');
      hoistHelmets(template);
      templates.set(name, template);
    }

    if (!definitions.has(name)) {
      reportOnce(`"${name}" has a template but no logic`);
      definitions.set(name, DCLogic);
    }
    return { template, Logic: definitions.get(name) };
  }

  function construct(Logic, name, props) {
    try {
      const logic = new Logic(props);
      logic.props = props;
      return logic;
    } catch (error) {
      console.error(`[dc] ${name}: the constructor failed`, error);
      return new DCLogic(props);
    }
  }

  /**
   * Put a component on the page at the cursor. Its nodes sit between two
   * comments, because a component has no element of its own and may render
   * nothing; the comments keep its place for later renders.
   */
  function mountComponent(name, props, owner, source, cursor) {
    const component = findComponent(name);
    if (!component) return null;

    const record = {
      name,
      template: component.template,
      logic: construct(component.Logic, name, props),
      start: document.createComment(`dc:${name}`),
      end: document.createComment(`/dc:${name}`),
      depth: owner ? owner.depth + 1 : 0,

      // Stamps for the editor; the mounted root has neither.
      file: owner ? name : null,
      importPath: source ? pathOf.get(source) : null,

      children: [],
      pending: [],
      mounted: true,
    };
    recordOf.set(record.logic, record);
    metaOf.set(record.start, { source, node: record.start, record });

    cursor.parent.insertBefore(record.start, cursor.node);
    cursor.parent.insertBefore(record.end, cursor.node);
    renderRecord(record);

    afterRender.push(() => {
      if (record.mounted) record.logic.componentDidMount?.();
    });
    return record;
  }

  /** Render a component's template into the space between its comments. */
  function renderRecord(record) {
    const cursor = {
      parent: record.start.parentNode,
      node: record.start.nextSibling,
      end: record.end,
      importPath: record.importPath,
    };
    const previousChildren = new Set(record.children);
    record.children = [];

    try {
      const vars = record.logic.renderVals() || {};
      renderChildren({ vars, outer: null, record }, record.template, cursor);
    } catch (error) {
      console.error(`[dc] ${record.name}: render failed`, error);

      // Show nothing instead of half a component: empty its space and let
      // go of every child, kept or just made.
      cursor.node = record.start.nextSibling;
      for (const child of record.children) previousChildren.add(child);
      record.children = [];
    }

    removeBetween(cursor.node, cursor.end);

    const keptChildren = new Set(record.children);
    for (const child of previousChildren) {
      if (!keptChildren.has(child)) unmount(child);
    }
  }

  /** Its nodes are already off the page; this ends the component's life. */
  function unmount(record) {
    if (!record.mounted) return;

    record.mounted = false;
    dirtyRecords.delete(record);
    safely(() => record.logic.componentWillUnmount?.());
    record.children.forEach(unmount);
  }

  // ---- Updates ----

  function mergeState(logic, partial) {
    const change =
      typeof partial === 'function'
        ? partial.call(logic, logic.state, logic.props)
        : partial;

    if (change != null) logic.state = { ...logic.state, ...change };
  }

  function queueUpdate(logic, partial, callback) {
    const record = recordOf.get(logic);

    // Not on the page (still being constructed, or already removed): there
    // is nothing to render again, so only the state changes.
    if (!record?.mounted) {
      mergeState(logic, partial);
      return;
    }

    record.pending.push({ partial, callback });
    dirtyRecords.add(record);

    // Every change made before the browser's next turn shares one render.
    if (flushScheduled) return;
    flushScheduled = true;
    queueMicrotask(flushUpdates);
  }

  /** Render a mounted component again, with new props when its parent has them. */
  function updateRecord(record, props) {
    const logic = record.logic;
    const prevProps = logic.props;
    const prevState = logic.state;
    const updates = record.pending;

    record.pending = [];
    dirtyRecords.delete(record);
    if (props) logic.props = props;
    for (const update of updates) {
      safely(() => mergeState(logic, update.partial));
    }

    renderRecord(record);

    afterRender.push(() => logic.componentDidUpdate?.(prevProps, prevState));
    for (const update of updates) {
      if (update.callback) afterRender.push(() => update.callback.call(logic));
    }
  }

  function flushUpdates() {
    flushScheduled = false;

    // Parents first: rendering a parent renders its children with their
    // pending state, which takes them off the list.
    const batch = Array.from(dirtyRecords).sort((a, b) => a.depth - b.depth);
    for (const record of batch) {
      if (dirtyRecords.has(record)) updateRecord(record);
    }

    runAfterRender();
  }

  function runAfterRender() {
    const effects = afterRender;
    afterRender = [];

    effects.forEach(safely);
  }

  // ---- Rendering a template ----

  /*
   * A cursor walks the nodes that the last render left in one parent:
   * `node` is the next one that may be reused and `end` is where this
   * render's space stops. `importPath` is set only at the top level of an
   * imported component, to stamp its outermost elements.
   */

  function removeBetween(from, to) {
    let node = from;

    while (node && node !== to) {
      const next = node.nextSibling;
      node.remove();
      node = next;
    }
  }

  /**
   * Find what this template node rendered last time. A template's nodes
   * always render in the same order, so anything left before the match
   * belongs to a branch or a list item that is gone now, and is removed.
   * With no match the caller makes a new node at the cursor.
   */
  function claim(cursor, source, componentName) {
    let node = cursor.node;

    while (node && node !== cursor.end) {
      const meta = metaOf.get(node);

      // A child component's nodes belong to it, so step over all of them.
      const last = meta?.record ? meta.record.end : node;
      const isSameComponent =
        !meta?.record || meta.record.name === componentName;

      if (meta?.source === source && isSameComponent) {
        removeBetween(cursor.node, node);
        cursor.node = last.nextSibling;
        return meta;
      }
      node = last.nextSibling;
    }
    return null;
  }

  function renderChildren(scope, sourceParent, cursor) {
    for (const source of sourceParent.childNodes) {
      if (source.nodeType === Node.TEXT_NODE) renderText(scope, source, cursor);
      if (source.nodeType === Node.ELEMENT_NODE)
        renderTag(scope, source, cursor);
    }
  }

  function renderTag(scope, source, cursor) {
    switch (source.localName) {
      case 'helmet':
        return;
      case 'sc-if':
        if (readAttribute(scope, source, 'value')) {
          renderChildren(scope, source, cursor);
        }
        return;
      case 'sc-for':
        renderLoop(scope, source, cursor);
        return;
      case 'dc-import':
        renderImport(scope, source, cursor);
        return;
      default:
        renderElement(scope, source, cursor);
    }
  }

  function renderLoop(scope, source, cursor) {
    const list = readAttribute(scope, source, 'list');
    if (!Array.isArray(list)) return;

    const itemName = source.getAttribute('as') || 'item';

    list.forEach((item, index) => {
      // No prototype, so a hole named `toString` does not find one here.
      const vars = Object.create(null);
      vars[itemName] = item;
      vars.$index = index;

      renderChildren(
        { vars, outer: scope, record: scope.record },
        source,
        cursor
      );
    });
  }

  function renderText(scope, source, cursor) {
    const text = joinParts(scope, parseString(source.data).parts, textOf);
    const meta = claim(cursor, source);

    if (!meta) {
      const node = document.createTextNode(text);
      metaOf.set(node, { source, node });
      cursor.parent.insertBefore(node, cursor.node);
    } else if (meta.node.data !== text) {
      meta.node.data = text;
    }
  }

  const camelCase = (name) =>
    name.replace(/-([a-z0-9])/g, (_, letter) => letter.toUpperCase());

  function readProps(scope, source) {
    const props = {};

    for (const attribute of source.attributes) {
      const name = attribute.name;
      if (name === 'name' || name.startsWith('hint-')) continue;

      props[camelCase(name)] = readValue(scope, attribute.value);
    }
    return props;
  }

  function renderImport(scope, source, cursor) {
    const owner = scope.record;
    const name = String(readAttribute(scope, source, 'name') ?? '');
    const props = readProps(scope, source);

    const meta = claim(cursor, source, name);
    if (meta) {
      updateRecord(meta.record, props);
      owner.children.push(meta.record);
      return;
    }

    if (owner.depth >= MAX_IMPORT_DEPTH) {
      reportOnce(`"${name}" is imported more than ${MAX_IMPORT_DEPTH} deep`);
      return;
    }

    const record = mountComponent(name, props, owner, source, cursor);
    if (record) owner.children.push(record);
  }

  function renderElement(scope, source, cursor) {
    let meta = claim(cursor, source);
    const isNew = !meta;

    if (isNew) {
      const node = document.createElementNS(
        source.namespaceURI,
        source.localName
      );
      meta = { source, node, attributes: new Map(), handlers: new Map() };
      metaOf.set(node, meta);
    }

    // Children come first: a select can only take its value once its
    // options exist. A new element joins the page last, complete.
    const element = meta.node;
    const inside = { parent: element, node: element.firstChild, end: null };
    renderChildren(scope, source, inside);
    // What is left belongs to a branch or list item that is gone now.
    removeBetween(inside.node, inside.end);

    patchElement(meta, describeElement(scope, source, element, cursor));
    if (isNew) cursor.parent.insertBefore(element, cursor.node);
  }

  // ---- Elements ----

  function styleText(style) {
    let text = '';

    for (const [key, value] of Object.entries(style)) {
      if (value == null || value === false || value === '') continue;

      const property = key.startsWith('--')
        ? key
        : key.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
      const isLength =
        typeof value === 'number' && value !== 0 && !UNITLESS_STYLES.has(key);

      text += `${property}:${value}${isLength ? 'px' : ''};`;
    }
    return text;
  }

  /** Work out what an element should carry for this render, touching nothing. */
  function describeElement(scope, source, element, cursor) {
    const wanted = {
      attributes: new Map(),
      properties: new Map(),
      handlers: new Map(),
      ref: null,
    };

    for (const attribute of source.attributes) {
      const name =
        ATTRIBUTE_ALIASES.get(attribute.name.toLowerCase()) || attribute.name;
      if (name.startsWith('hint-')) continue;

      if (parseString(attribute.value).hasHoles) {
        const value = readValue(scope, attribute.value);
        describeFilledAttribute(wanted, element, name, value);
      } else if (name !== 'ref') {
        wanted.attributes.set(name, attribute.value);
      }
    }

    // A link out of the frame opens in a new tab; the frame cannot show it.
    const href = wanted.attributes.get('href');
    if (source.localName === 'a' && href && WEB_LINK.test(href)) {
      wanted.attributes.set('target', '_blank');
      wanted.attributes.set('rel', 'noopener');
    }

    wanted.attributes.set('data-dc-path', pathOf.get(source));
    if (scope.record.file !== null) {
      wanted.attributes.set('data-dc-file', scope.record.file);
    }
    if (cursor.importPath != null) {
      wanted.attributes.set('data-dc-import', cursor.importPath);
    }
    return wanted;
  }

  /** Sort one attribute whose value came from a hole into the right kind. */
  function describeFilledAttribute(wanted, element, name, value) {
    const eventName = name.toLowerCase();
    const isFunction = typeof value === 'function';

    // A handler is only ever a listener. A value from a hole never becomes
    // an `onclick` attribute, which the browser would run as code.
    // `open` and the like are not handlers: an element's handler property
    // starts out null, where theirs hold a value.
    const isHandlerName =
      EVENT_ATTRIBUTE.test(name) &&
      eventName in element &&
      element[eventName] === null;
    if (EVENT_ATTRIBUTE.test(name) && (isFunction || isHandlerName)) {
      if (isFunction) wanted.handlers.set(eventName.slice(2), value);
      return;
    }

    if (name === 'ref') {
      wanted.ref = value;
      return;
    }

    if (PROPERTY_ATTRIBUTES.has(name) && name in element) {
      wanted.properties.set(name, value);
      return;
    }

    let text = value;
    if (name === 'style' && value && typeof value === 'object') {
      text = styleText(value);
    }

    if (text === true) wanted.attributes.set(name, '');
    else if (text !== false && text != null) {
      wanted.attributes.set(name, String(text));
    }
  }

  /** The browser event a React-style handler name listens to on this element. */
  function eventType(element, name) {
    // React's onChange fires on every edit; the browser's change event
    // waits for the field to lose focus.
    const tag = element.localName;
    const isEditedLive =
      tag === 'textarea' ||
      tag === 'select' ||
      (tag === 'input' &&
        !['checkbox', 'radio', 'file'].includes(element.type));

    if (name === 'change' && isEditedLive) return 'input';
    return EVENT_ALIASES.get(name) || name;
  }

  /**
   * The one listener for every element and event. It finds the handler when
   * the event fires, so a render swaps the stored function and the next
   * event reaches the newest one.
   */
  function callHandlers(event) {
    const element = event.currentTarget;
    const handlers = metaOf.get(element)?.handlers.get(event.type) || [];

    for (const handler of handlers) handler.call(element, event);
  }

  function patchListeners(meta, namedHandlers) {
    const element = meta.node;
    const handlers = new Map();

    // Two names can share an event: onInput and onChange on a text field.
    for (const [name, handler] of namedHandlers) {
      const type = eventType(element, name);
      handlers.set(type, [...(handlers.get(type) || []), handler]);
    }

    for (const type of meta.handlers.keys()) {
      if (!handlers.has(type)) element.removeEventListener(type, callHandlers);
    }
    for (const type of handlers.keys()) {
      if (!meta.handlers.has(type))
        element.addEventListener(type, callHandlers);
    }
    meta.handlers = handlers;
  }

  function setAttribute(element, name, value) {
    // Older SVG links its images and symbols through this namespace.
    if (name.startsWith('xlink:')) {
      element.setAttributeNS(XLINK_NAMESPACE, name, value);
    } else {
      element.setAttribute(name, value);
    }
  }

  function setProperty(element, name, value) {
    const wanted = name === 'value' ? attributeTextOf(value) : Boolean(value);

    // Compared with the live element, not the last render: typing changes
    // a field's value, and writing the same text back would move the caret.
    if (element[name] !== wanted) element[name] = wanted;
  }

  function assignRef(ref, element) {
    if (typeof ref === 'function') ref(element);
    else if (ref && typeof ref === 'object') ref.current = element;
  }

  /** Change the element only where this render differs from the last. */
  function patchElement(meta, wanted) {
    const element = meta.node;

    for (const name of meta.attributes.keys()) {
      if (!wanted.attributes.has(name)) element.removeAttribute(name);
    }
    for (const [name, value] of wanted.attributes) {
      if (meta.attributes.get(name) !== value) {
        setAttribute(element, name, value);
      }
    }
    meta.attributes = wanted.attributes;

    // After the attributes: an input's type decides how its value is read
    // and which event its onChange listens to.
    for (const [name, value] of wanted.properties) {
      setProperty(element, name, value);
    }
    patchListeners(meta, wanted.handlers);

    if (wanted.ref !== meta.ref) {
      meta.ref = wanted.ref;
      afterRender.push(() => assignRef(wanted.ref, element));
    }
  }

  // ---- Page ----

  function mount(name) {
    if (!document.body) {
      const mountWhenParsed = () => mount(name);
      document.addEventListener('DOMContentLoaded', mountWhenParsed, {
        once: true,
      });
      return;
    }

    const atEndOfBody = { parent: document.body, node: null, end: null };
    mountComponent(name, {}, null, null, atEndOfBody);
    runAfterRender();
  }

  // Another artboard is not a page the frame can load: a link to one stays put.
  document.addEventListener('click', (event) => {
    const target = event.target;
    const link = target instanceof Element ? target.closest('a[href]') : null;
    if (link && ARTBOARD_LINK.test(link.getAttribute('href')))
      event.preventDefault();
  });

  window.__dc = { define, mount, DCLogic };
})();
