/**
 * The page's controls, for the fallback's model: the check's widget,
 * frames, tiles and sliders, and its Verify-type button, each with a ref
 * that stays on its element for the run, and the few things done to one by
 * ref (look, click, drag). Nothing else on the page is ever handed out or
 * pressed: only what is inside the check's own frames, widget or puzzle,
 * or a Verify-type button in the widget's form or right beside it (never
 * Continue, Confirm, Submit or Next, the page's own action), and never a
 * control any of whose labels, or any control around it, reads like
 * buying, paying or deleting. That is decided in the page when a ref is
 * handed out, and again on the node at the very point a click or drag
 * lands (hit-tested through shadow roots), with the pointer already there,
 * just before the button goes down. Reads no page text beyond a short
 * label per control.
 */
import { checkFrames, isCheckFrame } from './detect.ts';
import type { Page } from './page.ts';
import { puzzleHolders, tileElements } from './page.ts';

/** The attribute a control's ref is kept in, on the element itself. */
const refAttribute = 'data-solver-ref';
/** A ref: the run's own prefix, then a number no other control of the run has. */
export const refPattern = /^[a-z]{6}-\d+$/;
/** Longest label kept. */
const labelLength = 40;
/** Most controls one snapshot lists. */
const mostControls = 80;
/** Most candidates read from one frame. */
const mostPerFrame = 300;
/** How far from a widget outside any form, in CSS pixels, a button still counts as beside it. */
const besidePx = 150;

/**
 * Whole labels of a button that only answers the check, by language. Never
 * Continue, Confirm, Submit or Next: those are the page's own action, which
 * the calling agent presses knowing what its owner wants. Nor a bare
 * "Check" or "Überprüfen", which are also lookup and checkout-review
 * buttons.
 */
const verifyLabels: Readonly<Record<string, readonly string[]>> = {
  en: [
    'verify',
    'verify me',
    'verify you are human',
    "i'm not a robot",
    'im not a robot',
    'i am not a robot',
    "i'm human",
    'i am human',
  ],
  de: ['verifizieren', 'ich bin kein roboter', 'ich bin ein mensch'],
  es: ['no soy un robot', 'soy humano'],
  fr: ['vérifier', 'je ne suis pas un robot', 'je suis humain'],
  it: ['verifica', 'non sono un robot', 'sono umano'],
  // `verificar` is both Spanish and Portuguese.
  pt: ['verificar', 'não sou um robô', 'sou humano'],
};
const escaped = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
/** A whole label that only answers the check, with trailing punctuation allowed. */
const verifiesCheck = new RegExp(
  `^(${Object.values(verifyLabels).flat().map(escaped).join('|')})[\\s.!?…→]*$`,
  'u'
);
/** Labels of the page's own buttons that submit its form: the calling agent's to press. */
const submitsFormLabels: Readonly<Record<string, readonly string[]>> = {
  en: [
    'continue',
    'next',
    'submit',
    'confirm',
    'proceed',
    'done',
    'finish',
    'sign up',
    'sign in',
    'log in',
    'register',
    'create account',
  ],
  de: [
    'weiter',
    'fortfahren',
    'absenden',
    'senden',
    'bestätigen',
    'registrieren',
    'anmelden',
    'konto erstellen',
  ],
  es: [
    'continuar',
    'siguiente',
    'enviar',
    'confirmar',
    'registrarse',
    'iniciar sesión',
    'crear cuenta',
  ],
  fr: [
    'continuer',
    'suivant',
    'envoyer',
    'valider',
    'confirmer',
    "s'inscrire",
    'se connecter',
    'créer un compte',
  ],
  it: [
    'continua',
    'avanti',
    'invia',
    'conferma',
    'registrati',
    'accedi',
    'crea account',
  ],
  pt: [
    'continuar',
    'próximo',
    'enviar',
    'confirmar',
    'cadastrar',
    'entrar',
    'criar conta',
  ],
};
const submitsForm = new RegExp(
  `^(${Object.values(submitsFormLabels).flat().map(escaped).join('|')})(\\s|\\W|$)`,
  'u'
);
/** Words that make a pressable control never ours, wherever it is: deciding these is a person's. */
const neverPress =
  /\b(buy|pay|payment|purchase|order|checkout|check out|delete|remove|cancel|unsubscribe|subscribe|subscription|transfer|send|money|donate|withdraw|close account|sign out|log ?out)\b/;

/** The check's own controls come first, so a page full of buttons can't push them out. */
const roleOrder: readonly Role[] = [
  'puzzle',
  'tile',
  'widget',
  'slider',
  'checkbox',
  'frame',
  'button',
];

export type Role =
  | 'puzzle'
  | 'tile'
  | 'widget'
  | 'frame'
  | 'slider'
  | 'checkbox'
  | 'button';

export type Control = {
  readonly ref: string;
  readonly role: Role;
  readonly label: string;
  /** A tile's place in its puzzle, row-major from 0. */
  readonly tile?: number;
};

export type Snapshot = {
  /** Each frame's host, the page's own first. */
  readonly frames: readonly string[];
  readonly controls: readonly Control[];
};

/** What the page function below is given. */
type ClassifyArguments = {
  /** Refs this run has given out: any other value with the prefix was planted, and is replaced. */
  readonly assigned: readonly string[];
  /** The ref to give an element of ours that has none of this run's yet; none when only judging. */
  readonly nextRef?: string;
  readonly attribute: string;
  /** The attribute and value marking the control a click is meant for. */
  readonly armedAttribute: string;
  readonly armed?: string;
  readonly holders: string;
  readonly tiles: string;
  readonly checkFrames: readonly {
    readonly host: string;
    readonly path: string;
  }[];
  readonly verifiesCheck: string;
  readonly submitsForm: string;
  readonly neverPress: string;
  readonly besidePx: number;
  readonly labelLength: number;
  /** A role to give the element whatever it is (a puzzle's tile). */
  readonly role?: Role;
};

/** What the page says of one element. */
type Classified = {
  readonly visible: boolean;
  readonly role: Role;
  readonly label: string;
  /** Inside the check, or its Verify-type button: the only kind handed out or pressed. */
  readonly ours: boolean;
  /** A visible, enabled button of the page's own in the widget's form or beside it: the calling agent's to press. */
  readonly pageAction: boolean;
  /** Whether the element, or one around it (through shadow roots), is the one a click is meant for. */
  readonly armed: boolean;
  /** Its ref, set only when it is ours and a ref was offered. */
  readonly ref?: string;
};

/**
 * Runs in the page, on one element (or, for a point that was hit, the
 * control it belongs to): its role, its short label, and whether it is one
 * of the check's own controls. Self-contained, as a page function must be.
 */
const classify = (element: unknown, given: ClassifyArguments): Classified => {
  type Rect = {
    readonly left: number;
    readonly right: number;
    readonly top: number;
    readonly bottom: number;
    readonly width: number;
    readonly height: number;
  };
  type Node = {
    readonly nodeType: number;
    readonly tagName: string;
    getAttribute(name: string): string | null;
    setAttribute(name: string, value: string): void;
    matches(selector: string): boolean;
    closest(selector: string): Node | null;
    contains(other: Node): boolean;
    querySelectorAll(selector: string): ArrayLike<Node>;
    getClientRects(): { readonly length: number };
    getBoundingClientRect(): Rect;
    getRootNode(): { readonly host?: Node };
    readonly parentElement: Node | null;
    readonly textContent: string | null;
    readonly value?: string;
    readonly src?: string;
    readonly control?: Node | null;
  };
  const scope = globalThis as unknown as {
    readonly document: {
      querySelectorAll(selector: string): ArrayLike<Node>;
      getElementById(id: string): Node | null;
    };
    readonly location: { readonly href: string };
    readonly top: unknown;
  };
  const { document } = scope;
  const pressables =
    'button, [role="button"], [role="checkbox"], [role="slider"], a[href], input, select, label, summary, [onclick]';
  const received = element as Node;
  const hit =
    received.nodeType === 1 ? received : (received.parentElement ?? received);
  // A point that was hit belongs to the control around it.
  const node =
    given.role === undefined
      ? (hit.closest(
          `${pressables}, [data-sitekey], iframe, ${given.holders}`
        ) ?? hit)
      : hit;
  const short = (text: string | null | undefined): string =>
    (text ?? '').replace(/\s+/g, ' ').trim();
  const normalized = (text: string): string =>
    text.normalize('NFKC').replace(/’/g, "'").toLowerCase();
  /** Every label a control shows or announces, the accessible name first. */
  const labelsOf = (control: Node): string[] =>
    [
      control.getAttribute('aria-label'),
      ...(control.getAttribute('aria-labelledby') ?? '')
        .split(/\s+/)
        .filter((id) => id !== '')
        .map((id) => document.getElementById(id)?.textContent ?? ''),
      control.getAttribute('alt'),
      control.getAttribute('title'),
      control.matches('input') ? (control.value ?? null) : null,
      control.textContent,
    ]
      .map(short)
      .filter((text) => text !== '');
  const labels = labelsOf(node);
  const denied = new RegExp(given.neverPress, 'u');
  const verifier = new RegExp(given.verifiesCheck, 'u');
  const submitter = new RegExp(given.submitsForm, 'u');
  // Up through shadow roots: a shadow host is around what it holds.
  const composedParent = (control: Node): Node | null =>
    control.parentElement ?? control.getRootNode().host ?? null;
  // Every control a click on this one also reaches, itself first.
  const pressedAround = (): Node[] => {
    const found: Node[] = [];
    let around: Node | null = node;
    while (around !== null) {
      if (around === node || around.matches(pressables)) found.push(around);
      around = composedParent(around);
    }
    return found;
  };
  // Elements around it that announce a label (a shadow host's aria-label, say).
  const labelledAround = (): Node[] => {
    const found: Node[] = [];
    let around: Node | null = composedParent(node);
    while (around !== null) {
      if (
        around.getAttribute('aria-label') !== null ||
        around.getAttribute('title') !== null
      )
        found.push(around);
      around = composedParent(around);
    }
    return found;
  };

  const inCheckFrame = ((): boolean => {
    // Only a subframe can be a check's own.
    if (scope.top === globalThis) return false;
    try {
      const url = new URL(scope.location.href);
      return given.checkFrames.some(
        ({ host, path }) => url.host === host && url.pathname.startsWith(path)
      );
    } catch {
      return false;
    }
  })();
  const visibleBox = (control: Node): boolean => {
    const box = control.getBoundingClientRect();
    return (
      control.getClientRects().length > 0 && box.width > 0 && box.height > 0
    );
  };
  const checkFrameElement = (frame: Node): boolean => {
    if (!frame.matches('iframe')) return false;
    try {
      const url = new URL(frame.src ?? '');
      return given.checkFrames.some(
        ({ host, path }) => url.host === host && url.pathname.startsWith(path)
      );
    } catch {
      return false;
    }
  };
  const pageFields =
    'input:not([type="hidden"]):not([type="range"]):not([type="checkbox"]), select, textarea:not([name$="-response"])';
  // A widget element that is none of the page's own controls, forms or
  // regions, and holds nothing pressable but the check's frames.
  // A widget keeps its token in a hidden input of its own: that is not a control.
  const pressablesInside = pressables.replace(
    'input,',
    'input:not([type="hidden"]),'
  );
  const widgetElement = (widget: Node): boolean =>
    !widget.matches(pressables) &&
    !['FORM', 'BODY', 'MAIN', 'HTML'].includes(widget.tagName) &&
    widget.querySelectorAll(`${pressablesInside}, ${pageFields}`).length === 0;
  const textOf = (control: Node): string => short(control.textContent);
  // A captcha-named element that holds a puzzle and nothing of the page's
  // own: its buttons are image tiles or Verify-type, nothing else.
  const puzzleElement = (holder: Node): boolean => {
    if (!holder.matches(given.holders)) return false;
    if (holder.querySelectorAll(`form, a[href], ${pageFields}`).length > 0)
      return false;
    const buttonsOk = Array.from(
      holder.querySelectorAll(
        'button, [role="button"], input[type="submit"], input[type="button"]'
      )
    ).every(
      (button) =>
        (textOf(button) === '' &&
          button.querySelectorAll(given.tiles).length === 1) ||
        (labelsOf(button).length > 0 &&
          labelsOf(button).every((text) => verifier.test(normalized(text))))
    );
    if (!buttonsOk) return false;
    const tiles = holder.querySelectorAll(given.tiles).length;
    const sliders = holder.querySelectorAll(
      'input[type="range"], [role="slider"]'
    ).length;
    return tiles === 9 || tiles === 16 || sliders > 0;
  };
  const puzzleAround = (control: Node): Node | undefined => {
    let holder = control.closest(given.holders);
    while (holder !== null) {
      if (puzzleElement(holder)) return holder;
      holder = holder.parentElement?.closest(given.holders) ?? null;
    }
    return undefined;
  };
  const holder = puzzleAround(node);
  const widgets = Array.from(
    document.querySelectorAll('[data-sitekey]')
  ).filter(widgetElement);
  const checkIframes = Array.from(document.querySelectorAll('iframe')).filter(
    checkFrameElement
  );
  // The anchor of a check, as seen: its widget or frame, never reCAPTCHA's challenge popup.
  const anchors = [
    ...widgets,
    ...checkIframes.filter((frame) => !(frame.src ?? '').includes('/bframe')),
  ].filter(visibleBox);
  // Form membership is structural: a hidden widget's form still counts.
  const forms = [...widgets, ...checkIframes].flatMap((anchor) => {
    const form = anchor.closest('form');
    return form === null ? [] : [form];
  });

  const role: Role =
    given.role ??
    (node.matches('[data-sitekey]') && widgetElement(node)
      ? 'widget'
      : node.matches(given.holders) && puzzleElement(node)
        ? 'puzzle'
        : node.matches('iframe')
          ? 'frame'
          : node.matches('input[type="range"], [role="slider"]')
            ? 'slider'
            : node.matches('input[type="checkbox"], [role="checkbox"]')
              ? 'checkbox'
              : holder !== undefined &&
                  (node.matches(given.tiles) ||
                    node.querySelectorAll(given.tiles).length === 1)
                ? 'tile'
                : 'button');

  // A click on a control is a click on every control around it: any of them denied denies it.
  const deniedAround = (): boolean =>
    pressedAround().some((around) =>
      labelsOf(around).some((text) => denied.test(normalized(text)))
    ) ||
    labelledAround().some((around) =>
      [around.getAttribute('aria-label'), around.getAttribute('title')].some(
        (text) => text !== null && denied.test(normalized(text))
      )
    );
  // A label passes its click to its control: one whose control is elsewhere is never ours.
  const label = node.closest('label');
  const labelElsewhere =
    label !== null &&
    label.control !== undefined &&
    label.control !== null &&
    label.control !== node &&
    !node.contains(label.control);
  const gap = (first: Rect, second: Rect): number =>
    Math.max(
      first.left - second.right,
      second.left - first.right,
      first.top - second.bottom,
      second.top - first.bottom,
      0
    );
  const inWidget = widgets.some((widget) => widget.contains(node));
  const formAround = forms.find((form) => form.contains(node));
  const beside =
    forms.length === 0 &&
    anchors.some(
      (anchor) =>
        gap(anchor.getBoundingClientRect(), node.getBoundingClientRect()) <=
        given.besidePx
    );
  const verifyLabels = (control: Node): boolean =>
    labelsOf(control).length > 0 &&
    labelsOf(control).every((text) => verifier.test(normalized(text)));
  // It and every control around it answer only the check: a Verify span inside a Continue button doesn't.
  const verifyType = pressedAround().every(verifyLabels);

  const ours = ((): boolean => {
    if (role !== 'puzzle' && role !== 'frame' && deniedAround()) return false;
    if (labelElsewhere) return false;
    if (inCheckFrame) return true;
    if (role === 'frame') return checkFrameElement(node);
    if (role === 'widget' || role === 'puzzle') return true;
    // A tile is a picture, with no words of its own.
    if (role === 'tile') return holder !== undefined && textOf(node) === '';
    if (role === 'slider' || role === 'checkbox')
      return holder !== undefined || inWidget;
    // A button: every label it has must only answer the check.
    if (!verifyType) return false;
    if (holder !== undefined || inWidget) return true;
    // In the widget's form only when that form asks nothing else of the page (a code, a password).
    if (formAround !== undefined)
      return formAround.querySelectorAll(pageFields).length === 0;
    return beside;
  })();

  const visible = node.getClientRects().length > 0;
  const enabled =
    !node.matches(':disabled') && node.getAttribute('aria-disabled') !== 'true';
  // A button that submits the page's form (Continue, Sign up), never one that backs out or deletes.
  const submitsPage =
    node.matches('button[type="submit"], input[type="submit"]') ||
    (labels.length > 0 &&
      labels.every((text) => submitter.test(normalized(text))));
  const pageAction =
    role === 'button' &&
    !ours &&
    !inCheckFrame &&
    visible &&
    enabled &&
    submitsPage &&
    !deniedAround() &&
    (formAround !== undefined || beside);

  // Marked through shadow roots: the hit may sit inside the meant control's shadow tree.
  let armed = false;
  if (given.armed !== undefined) {
    let around: Node | null = hit;
    while (around !== null && !armed) {
      armed = around.getAttribute(given.armedAttribute) === given.armed;
      around = around.parentElement ?? around.getRootNode().host ?? null;
    }
  }

  let ref: string | undefined;
  if (ours && given.nextRef !== undefined) {
    const kept = node.getAttribute(given.attribute);
    ref = kept !== null && given.assigned.includes(kept) ? kept : given.nextRef;
    node.setAttribute(given.attribute, ref);
  }
  return {
    visible,
    role,
    label: (labels[0] ?? '').slice(0, given.labelLength),
    ours,
    pageAction,
    armed,
    ...(ref === undefined ? {} : { ref }),
  };
};

const candidates = [
  puzzleHolders,
  '[data-sitekey]',
  'iframe',
  'input[type="range"]',
  '[role="slider"]',
  'input[type="checkbox"]',
  '[role="checkbox"]',
  'button',
  '[role="button"]',
  'input[type="submit"]',
  'input[type="button"]',
].join(', ');

/** `classify`, as the function CDP runs on a node it hit. */
const judgeSource = `function (given) { return (${classify.toString()})(this, given); }`;

const hostOf = (url: string): string => {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
};

/** How long one action on a control may take. */
const actionMs = 5_000;
/** Longest drag, either way, in CSS pixels. */
const mostDrag = 1_000;
/** Roles a drag may start on. */
const draggable: ReadonlySet<Role> = new Set([
  'slider',
  'tile',
  'puzzle',
  'frame',
]);
const armedAttribute = 'data-solver-armed';

/** A point in the page's viewport, in CSS pixels of its main frame. */
export type Point = { readonly x: number; readonly y: number };

/** What an action on a control came to. */
export type Acted = 'done' | 'missing' | 'refused';

/** One run's view of the page's controls. */
export type Controls = {
  /** Lists the check's controls in every frame; a control keeps its ref for the run. */
  readonly snapshot: () => Promise<Snapshot>;
  /** The role a ref was handed out with; undefined for one this run never handed out. */
  readonly roleOf: (ref: string) => Role | undefined;
  /** A PNG of the control, as base64; undefined when the ref names nothing of ours. */
  readonly screenshot: (ref: string) => Promise<string | undefined>;
  /** Clicks the control: `missing` when the ref names nothing of ours, `refused` when something else is where the click would land. */
  readonly click: (ref: string) => Promise<Acted>;
  /** Drags a slider, tile, puzzle or check frame from its centre by `dx`, `dy`, ending inside its own puzzle, track or frame. */
  readonly drag: (ref: string, dx: number, dy: number) => Promise<Acted>;
  /**
   * Clicks a point only if what is there is one of the check's own
   * controls: a clicker's only way to click. What a clicker's own model
   * spends is outside the fallback's budget check.
   */
  readonly clickAt: (point: Point) => Promise<Acted>;
  /**
   * Whether the widget's form, or the space right beside a widget with no
   * form, has a visible, enabled button of the page's own (Continue,
   * Submit and the like) that the calling agent presses, never the fallback.
   */
  readonly pageButtonWaits: () => Promise<boolean>;
};

export const controlsOf = (page: Page): Controls => {
  // A prefix the page can't guess before it sees one.
  const prefix = Array.from(crypto.getRandomValues(new Uint8Array(6)), (byte) =>
    String.fromCharCode(97 + (byte % 26))
  ).join('');
  let next = 0;
  const assigned = new Set<string>();
  const issued = new Map<string, Role>();
  type Frame = ReturnType<Page['frames']>[number];
  type Handle = NonNullable<Awaited<ReturnType<Frame['$']>>>;

  const given = (
    extra: Pick<ClassifyArguments, 'nextRef' | 'armed' | 'role'>
  ): ClassifyArguments => ({
    assigned: [...assigned],
    attribute: refAttribute,
    armedAttribute,
    holders: puzzleHolders,
    tiles: tileElements,
    checkFrames,
    verifiesCheck: verifiesCheck.source,
    submitsForm: submitsForm.source,
    neverPress: neverPress.source,
    besidePx,
    labelLength,
    ...Object.fromEntries(
      Object.entries(extra).filter(([, value]) => value !== undefined)
    ),
  });

  /** Classifies one element, offering it the next ref; a ref it took is kept as this run's. */
  const look = async (handle: Handle, role?: Role): Promise<Classified> => {
    const nextRef = `${prefix}-${next}`;
    const seen = await handle.evaluate(classify, given({ nextRef, role }));
    if (seen.ref === nextRef) {
      next += 1;
      assigned.add(nextRef);
    }
    return seen;
  };

  /**
   * The element a ref names, checked again in the page: one this run handed
   * out, still the check's own. A page that copies a ref onto another
   * element gets nothing from it.
   */
  const elementOf = async (ref: string): Promise<Handle | undefined> => {
    const role = issued.get(ref);
    if (!refPattern.test(ref) || role === undefined) return undefined;
    for (const frame of page.frames()) {
      let found: Handle[];
      try {
        found = await frame.$$(`[${refAttribute}="${ref}"]`);
      } catch {
        // A frame that went away holds nothing.
        continue;
      }
      for (const handle of found) {
        const seen = await look(handle, role === 'tile' ? 'tile' : undefined);
        if (seen.ours && seen.ref === ref) return handle;
      }
    }
    return undefined;
  };

  /** Waits for the page to paint once, so what the pointer's arrival changed is in place. */
  const painted = () =>
    page.mainFrame().evaluate(
      () =>
        new Promise<void>((resolve) =>
          (
            globalThis as unknown as {
              requestAnimationFrame(run: () => void): void;
            }
          ).requestAnimationFrame(() => resolve())
        )
    );

  type Session = Awaited<
    ReturnType<ReturnType<Page['context']>['newCDPSession']>
  >;

  /** Marks `meant` for the judge, runs `use`, and unmarks it. */
  const marking = async <Value>(
    meant: Handle | undefined,
    use: (token: string | undefined) => Promise<Value>
  ): Promise<Value> => {
    if (meant === undefined) return use(undefined);
    const token = crypto.randomUUID();
    await meant.evaluate(
      (element, mark) =>
        (
          element as { setAttribute(name: string, value: string): void }
        ).setAttribute(mark.attribute, mark.token),
      { attribute: armedAttribute, token }
    );
    try {
      return await use(token);
    } finally {
      await meant
        .evaluate(
          (element, attribute) =>
            (
              element as { removeAttribute(name: string): void }
            ).removeAttribute(attribute),
          armedAttribute
        )
        .catch(() => undefined);
    }
  };

  /** Runs `use` with one DevTools session on the page: its pointer and its hit tests. */
  const withSession = async <Value>(
    use: (session: Session) => Promise<Value>
  ): Promise<Value> => {
    const session = await page.context().newCDPSession(page);
    try {
      await session.send('DOM.getDocument', { depth: 0 });
      return await use(session);
    } finally {
      await session.detach().catch(() => undefined);
    }
  };

  const pointer = (
    session: Session,
    type: 'mouseMoved' | 'mousePressed' | 'mouseReleased',
    { x, y }: Point
  ) =>
    session.send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: type === 'mouseMoved' ? 'none' : 'left',
      buttons: type === 'mousePressed' ? 1 : 0,
      clickCount: type === 'mouseMoved' ? 0 : 1,
    });

  /** Every frame's URL by its DevTools id, as the browser has it (never as the page says), and the main frame's id. */
  const frameUrls = async (session: Session) => {
    const { frameTree } = await session.send('Page.getFrameTree');
    const urls = new Map<string, string>();
    type Tree = {
      readonly frame: { readonly id: string; readonly url: string };
      readonly childFrames?: readonly Tree[];
    };
    const walk = (tree: Tree) => {
      urls.set(tree.frame.id, tree.frame.url);
      for (const child of tree.childFrames ?? []) walk(child);
    };
    walk(frameTree);
    // A frame in another process is its own target, named by its frame's id.
    const { targetInfos } = await session.send('Target.getTargets');
    for (const { type, targetId, url } of targetInfos)
      if (type === 'iframe' && !urls.has(targetId)) urls.set(targetId, url);
    return { urls, main: frameTree.frame.id };
  };

  /**
   * Whether the node at `point` now, hit-tested by the browser through
   * shadow roots, is one of the check's own controls and, when `token`
   * marks the meant control, that control or inside it. A frame counts as
   * the check's only by the URL the browser loaded in it.
   */
  const judge = async (
    session: Session,
    point: Point,
    token: string | undefined
  ): Promise<boolean> => {
    try {
      const { urls, main } = await frameUrls(session);
      // The hit test takes the document's coordinates; the press, the viewport's.
      const { cssVisualViewport } = await session.send('Page.getLayoutMetrics');
      const { backendNodeId, frameId } = await session.send(
        'DOM.getNodeForLocation',
        {
          x: Math.round(point.x + cssVisualViewport.pageX),
          y: Math.round(point.y + cssVisualViewport.pageY),
          includeUserAgentShadowDOM: false,
          ignorePointerEventsNone: false,
        }
      );
      // A node in a subframe is ours only inside a check's own frame.
      if (frameId !== main && !isCheckFrame(urls.get(frameId) ?? ''))
        return false;
      const { object } = await session.send('DOM.resolveNode', {
        backendNodeId,
      });
      if (object.objectId === undefined) return false;
      const { result } = await session.send('Runtime.callFunctionOn', {
        objectId: object.objectId,
        functionDeclaration: judgeSource,
        arguments: [
          { value: given(token === undefined ? {} : { armed: token }) },
        ],
        returnByValue: true,
      });
      const seen = result.value as Classified | undefined;
      if (seen === undefined || !seen.ours) return false;
      // The widget's own element is a box, not a control: only its frame is pressed.
      if (seen.role === 'widget') return false;
      if (seen.role === 'frame') {
        const { node } = await session.send('DOM.describeNode', {
          backendNodeId,
        });
        return (
          node.frameId !== undefined &&
          isCheckFrame(urls.get(node.frameId) ?? '')
        );
      }
      return token === undefined || seen.armed;
    } catch {
      return false;
    }
  };

  /** A point as the browser hit-tests and clicks it: whole CSS pixels, the same for both. */
  const whole = ({ x, y }: Point): Point => ({
    x: Math.round(x),
    y: Math.round(y),
  });

  /**
   * Moves the pointer to `point`, lets the page react, then presses only if
   * the node there is still the check's (and `meant`'s), with nothing but
   * the press in between, on the same DevTools session.
   */
  const pressAt = (at: Point, meant?: Handle): Promise<Acted> =>
    marking(meant, (token) =>
      withSession(async (session) => {
        const point = whole(at);
        await pointer(session, 'mouseMoved', point);
        await painted();
        if (!(await judge(session, point, token))) return 'refused';
        await pointer(session, 'mousePressed', point);
        await pointer(session, 'mouseReleased', point);
        return 'done';
      })
    );

  const centre = async (handle: Handle): Promise<Point | undefined> => {
    const box = await handle.boundingBox();
    return box === null
      ? undefined
      : { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  };

  /** Where a drag from `handle` may end: its check frame, else its puzzle, else its slider's track. */
  const dragBounds = async (handle: Handle) => {
    const frame = await handle.ownerFrame();
    if (frame !== null && isCheckFrame(frame.url()))
      return (await frame.frameElement()).boundingBox();
    const container = (
      await handle.evaluateHandle((element, holders) => {
        const node = element as {
          readonly tagName: string;
          closest(selector: string): unknown;
          readonly parentElement: unknown;
        };
        return node.tagName === 'IFRAME'
          ? node
          : (node.closest(holders) ?? node.parentElement ?? node);
      }, puzzleHolders)
    ).asElement();
    return container === null ? null : container.boundingBox();
  };

  const snapshot = async (): Promise<Snapshot> => {
    const frames = page.frames();
    const controls: Control[] = [];
    for (const frame of frames) {
      let handles: Handle[];
      try {
        handles = (await frame.$$(candidates)).slice(0, mostPerFrame);
      } catch {
        // A frame that went away lists nothing.
        continue;
      }
      for (const handle of handles) {
        try {
          const seen = await look(handle);
          if (!seen.visible || !seen.ours || seen.ref === undefined) continue;
          controls.push({ ref: seen.ref, role: seen.role, label: seen.label });
          if (seen.role !== 'puzzle') continue;
          for (const [tile, image] of (
            await handle.$$(tileElements)
          ).entries()) {
            const pressed = (
              await image.evaluateHandle(
                (element) =>
                  (element as { closest(selector: string): unknown }).closest(
                    'button, [role="button"]'
                  ) ?? element
              )
            ).asElement();
            if (pressed === null) continue;
            const tileSeen = await look(pressed, 'tile');
            if (tileSeen.ours && tileSeen.ref !== undefined)
              controls.push({
                ref: tileSeen.ref,
                role: 'tile',
                label: tileSeen.label,
                tile,
              });
          }
        } catch {
          // An element that went away lists nothing.
        }
      }
    }
    // A tile's button is listed once, as the tile.
    const tiles = new Set(
      controls.flatMap(({ ref, role }) => (role === 'tile' ? [ref] : []))
    );
    const unique = new Map<string, Control>();
    for (const control of controls)
      if (
        !unique.has(control.ref) &&
        (control.role === 'tile' || !tiles.has(control.ref))
      )
        unique.set(control.ref, control);
    const listed = [...unique.values()]
      .toSorted(
        (first, second) =>
          roleOrder.indexOf(first.role) - roleOrder.indexOf(second.role)
      )
      .slice(0, mostControls);
    for (const { ref, role } of listed) issued.set(ref, role);
    return {
      frames: frames.map((frame) => hostOf(frame.url())),
      controls: listed,
    };
  };

  return {
    snapshot,
    roleOf: (ref) => issued.get(ref),
    screenshot: async (ref) => {
      const element = await elementOf(ref);
      if (element === undefined) return undefined;
      const image = await element.screenshot({
        type: 'png',
        timeout: actionMs,
      });
      return image.toString('base64');
    },
    click: async (ref) => {
      const element = await elementOf(ref);
      if (element === undefined) return 'missing';
      // Scrolled in and ready, without clicking. A control that never gets
      // there (something else would take the click) is refused.
      try {
        await element.click({ trial: true, timeout: actionMs });
      } catch {
        return 'refused';
      }
      const point = await centre(element);
      if (point === undefined) return 'missing';
      return pressAt(point, element);
    },
    drag: async (ref, dx, dy) => {
      const role = issued.get(ref);
      if (role === undefined) return 'missing';
      if (!draggable.has(role)) return 'refused';
      const element = await elementOf(ref);
      if (element === undefined) return 'missing';
      await element.scrollIntoViewIfNeeded({ timeout: actionMs });
      const centred = await centre(element);
      const bounds = await dragBounds(element);
      if (centred === undefined || bounds === null) return 'missing';
      const clamp = (value: number) =>
        Math.max(-mostDrag, Math.min(mostDrag, value));
      const start = whole(centred);
      const end = whole({ x: start.x + clamp(dx), y: start.y + clamp(dy) });
      const inside =
        end.x >= bounds.x &&
        end.x <= bounds.x + bounds.width &&
        end.y >= bounds.y &&
        end.y <= bounds.y + bounds.height;
      if (!inside) return 'refused';
      return marking(element, (token) =>
        withSession(async (session) => {
          await pointer(session, 'mouseMoved', start);
          await painted();
          if (!(await judge(session, start, token))) return 'refused';
          await pointer(session, 'mousePressed', start);
          const steps = 12;
          for (let step = 1; step <= steps; step += 1)
            await pointer(session, 'mouseMoved', {
              x: Math.round(start.x + ((end.x - start.x) * step) / steps),
              y: Math.round(start.y + ((end.y - start.y) * step) / steps),
            });
          await painted();
          // Where it ends is judged too: if it isn't the check's, it goes back and lets go where it began.
          if (!(await judge(session, end, undefined))) {
            await pointer(session, 'mouseMoved', start);
            await pointer(session, 'mouseReleased', start);
            return 'refused';
          }
          await pointer(session, 'mouseReleased', end);
          return 'done';
        })
      );
    },
    clickAt: (point) => pressAt(point),
    pageButtonWaits: async () => {
      const frame = page.mainFrame();
      for (const handle of (await frame.$$(candidates)).slice(
        0,
        mostPerFrame
      )) {
        try {
          const seen = await handle.evaluate(classify, given({}));
          if (seen.pageAction) return true;
        } catch {
          // An element that went away waits on nothing.
        }
      }
      return false;
    },
  };
};
