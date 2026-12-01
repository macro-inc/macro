/**
 * The page's controls, for the fallback's model: the check's widget,
 * frames, tiles and sliders, and its Verify-type button, each with a ref
 * that names it for the run, and the few things done to one by ref (look,
 * click, drag). Nothing else on the page is ever handed out or pressed:
 * only what is inside the check's own frames, widget or puzzle, or a
 * Verify-type button in the widget's form or right beside it (never
 * Continue, Confirm, Submit or Next, the page's own action), and never a
 * control any of whose labels, or any control around it, reads like
 * buying, paying or deleting. That is decided in a DevTools isolated world
 * (the page's DOM, judged with built-ins the page can't touch) when a ref
 * is handed out, and again on the node at the very point a click or drag
 * lands (hit-tested through shadow roots), with the pointer already there,
 * just before the button goes down. Refs live with DevTools, as node ids,
 * never in the page. Reads no page text beyond a short label per control.
 */
import { checkFrames, isCheckFrame } from './detect.ts';
import type { Page } from './page.ts';
import { puzzleHolders, tileElements } from './page.ts';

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
/**
 * Words that make a pressable control never ours, by language, wherever it
 * is: deciding these is a person's. Each matches at the start of a word,
 * so a stem covers its forms (`kauf` covers kaufen, Kauf, kaufe).
 */
const neverPressWords: Readonly<Record<string, readonly string[]>> = {
  en: [
    'buy',
    'pay',
    'purchase',
    'order',
    'checkout',
    'check out',
    'delete',
    'remove',
    'cancel',
    'unsubscribe',
    'subscri',
    'transfer',
    'send',
    'money',
    'donate',
    'withdraw',
    'close account',
    'sign out',
    'log out',
    'logout',
  ],
  de: [
    'kauf',
    'bezahl',
    'zahl',
    'bestell',
    'kasse',
    'lösch',
    'entfern',
    'überweis',
    'geld senden',
    'abonn',
    'kündig',
    'spende',
    'abmelden',
  ],
  es: [
    'compra',
    'pagar',
    'pago',
    'pedido',
    'eliminar',
    'borrar',
    'quitar',
    'transferi',
    'enviar dinero',
    'suscrib',
    'cancelar',
    'donar',
    'cerrar sesión',
  ],
  fr: [
    'achet',
    'achat',
    'payer',
    'paiement',
    'command',
    'supprim',
    'retirer',
    'virement',
    'transférer',
    "envoyer de l'argent",
    'abonn',
    'résilier',
    'annuler',
    'don',
    'déconnexion',
  ],
  it: [
    'acquist',
    'compra',
    'paga',
    'ordin',
    'elimina',
    'cancella',
    'rimuovi',
    'trasferi',
    'invia denaro',
    'abbona',
    'annulla',
    'dona',
    'esci',
  ],
  pt: [
    'compra',
    'pagar',
    'pagamento',
    'pedido',
    'encomend',
    'excluir',
    'apagar',
    'remover',
    'transferi',
    'enviar dinheiro',
    'assin',
    'cancelar',
    'doar',
    'sair',
  ],
};

/** Case and diacritics folded, so `Lösch` and `losch` read the same. Also run in the page. */
const folded = (text: string): string =>
  text
    .normalize('NFKD')
    .replace(/[\p{M}\p{Cf}]/gu, '')
    .replace(/[‘’]/g, "'")
    .toLowerCase();

const escaped = (text: string): string =>
  text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
const alternatives = (table: Readonly<Record<string, readonly string[]>>) =>
  [...new Set(Object.values(table).flat().map(folded))].map(escaped).join('|');
/** A whole folded label that only answers the check, with trailing punctuation allowed. */
const verifiesCheck = new RegExp(
  `^(${alternatives(verifyLabels)})[\\s.!?…→]*$`,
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
  `^(${alternatives(submitsFormLabels)})([^\\p{L}\\p{N}]|$)`,
  'u'
);
/** A folded label with a never-press word at the start of any of its words. */
const neverPress = new RegExp(
  `(^|[^\\p{L}\\p{N}])(${alternatives(neverPressWords)})`,
  'u'
);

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
  /** Whether the element's frame is a check's own, by the URL the browser loaded in it. */
  readonly checkFrame: boolean;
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
    text
      .normalize('NFKD')
      .replace(/[\p{M}\p{Cf}]/gu, '')
      .replace(/[\u2018\u2019]/g, "'")
      .toLowerCase();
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

  // Whether its frame is a check's own, by the URL the browser loaded: told, never read from the page.
  const inCheckFrame = given.checkFrame;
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
    // A click on a puzzle reaches whatever is pressable around it: none may be denied or the page's own.
    if (
      role === 'puzzle' &&
      pressedAround()
        .slice(1)
        .some(
          (around) =>
            labelsOf(around).some((text) => denied.test(normalized(text))) ||
            !verifyLabels(around)
        )
    )
      return false;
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

/** The check's own kinds of element, read first so a page full of buttons can't crowd them out. */
const checkCandidates = [
  puzzleHolders,
  '[data-sitekey]',
  'iframe',
  'input[type="range"]',
  '[role="slider"]',
  'input[type="checkbox"]',
  '[role="checkbox"]',
].join(', ');
/** Buttons, read after, each kind under its own cap. */
const buttonCandidates = [
  'button',
  '[role="button"]',
  'input[type="submit"]',
  'input[type="button"]',
].join(', ');

const hostOf = (url: string): string => {
  try {
    return new URL(url).host;
  } catch {
    return '';
  }
};

/** Longest drag, either way, in CSS pixels. */
const mostDrag = 1_000;
/** Roles a drag may start on. */
const draggable: ReadonlySet<Role> = new Set([
  'slider',
  'tile',
  'puzzle',
  'frame',
]);
/** The name of the isolated world every judgment runs in. */
const worldName = 'captcha-solver';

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
  /** Whether a field named one of `names`, in a widget's form (or anywhere when none has one), holds a token. */
  readonly tokenInField: (names: readonly string[]) => Promise<boolean>;
};

type Session = Awaited<
  ReturnType<ReturnType<Page['context']>['newCDPSession']>
>;

/** One frame as DevTools reaches it: its session, its id there, its URL, and where its viewport sits in the page's. */
type FrameAccess = {
  readonly session: Session;
  readonly frameId: string;
  readonly url: string;
  /** Where its viewport sits in the page's now: read again after any scroll. */
  readonly offset: () => Promise<Point>;
};

/** The page functions below, as CDP runs them in the isolated world. */
const classifySource = classify.toString();

/** The document's elements matching a selector, and those in its open shadow roots, in order. */
const deepQuerySource = `const deepQuery = (selector) => {
    const found = [];
    const visit = (root) => {
      found.push(...root.querySelectorAll(selector));
      for (const host of root.querySelectorAll('*'))
        if (host.shadowRoot) visit(host.shadowRoot);
    };
    visit(document);
    return found;
  };`;

/**
 * Lists one frame's controls of ours: what each is, and the elements
 * themselves, which stay with DevTools, never marked in the page.
 */
const snapshotSource = `function (given, checks, buttons, most) {
  const classify = ${classifySource};
  ${deepQuerySource}
  const listed = [];
  const elements = [];
  const candidates = [...new Set([...deepQuery(checks).slice(0, most), ...deepQuery(buttons).slice(0, most)])];
  for (const element of candidates) {
    const seen = classify(element, given);
    if (!seen.visible || !seen.ours) continue;
    listed.push({ role: seen.role, label: seen.label });
    elements.push(element);
    if (seen.role !== 'puzzle') continue;
    Array.from(element.querySelectorAll(given.tiles)).forEach((image, tile) => {
      const pressed = image.closest('button, [role="button"]') ?? image;
      const tileSeen = classify(pressed, { ...given, role: 'tile' });
      if (!tileSeen.ours) return;
      listed.push({ role: 'tile', label: tileSeen.label, tile });
      elements.push(pressed);
    });
  }
  return { listed, elements };
}`;

/**
 * \`classify\` on the node it is called on, and whether that node is
 * \`meant\` or inside it, through shadow roots.
 */
const judgeSource = `function (given, meant) {
  const seen = (${classifySource})(this, given);
  let inside = false;
  let around = this.nodeType === 1 ? this : this.parentElement;
  while (meant !== undefined && meant !== null && around !== null && !inside) {
    inside = around === meant;
    around = around.parentElement ?? around.getRootNode().host ?? null;
  }
  return { ...seen, armed: inside };
}`;

/** Whether any of the frame's buttons is the page's own, waiting to submit. */
const pageActionSource = `function (given, buttons, most) {
  const classify = ${classifySource};
  ${deepQuerySource}
  return deepQuery(buttons).slice(0, most).some((element) => classify(element, given).pageAction);
}`;

const tokenSource = `function (names) {
  const forms = new Set(Array.from(document.querySelectorAll('[data-sitekey]')).map((widget) => widget.closest('form')).filter((form) => form !== null));
  return names.some((name) => Array.from(document.querySelectorAll('[name="' + name + '"]')).some((field) =>
    (field.value ?? '') !== '' && (forms.size === 0 || forms.has(field.closest('form')))));
}`;

/** Where a drag from this element may end: its puzzle, else its slider's track. */
const boundsSource = `function (holders) {
  return this.closest(holders) ?? this.parentElement ?? this;
}`;

/** One painted frame, or 200 ms when the tab doesn't paint (hidden, or busy). */
const paintedSource =
  '() => new Promise((resolve) => { requestAnimationFrame(() => resolve(true)); setTimeout(() => resolve(false), 200); })';

/** A handed-out control: where it is, as DevTools names it. */
type Issued = {
  readonly role: Role;
  readonly frameId: string;
  readonly backendNodeId: number;
};

/**
 * The controls of a page, judged in a DevTools isolated world: its own
 * built-ins, which the page can't rewrite, over the page's DOM, whose
 * attributes and text are only data. Elements are kept by DevTools node
 * id, never marked in the page, so a page can neither see a ref nor plant
 * one.
 */
export const controlsOf = (page: Page): Controls => {
  // A prefix a model can't mistake for anything else.
  const prefix = Array.from(crypto.getRandomValues(new Uint8Array(6)), (byte) =>
    String.fromCharCode(97 + (byte % 26))
  ).join('');
  let next = 0;
  const issued = new Map<string, Issued>();
  /** A control's ref by frame and node, so it keeps its ref across snapshots. */
  const refs = new Map<string, string>();

  const given = (checkFrame: boolean, role?: Role): ClassifyArguments => ({
    assigned: [],
    attribute: 'data-solver-ref',
    armedAttribute: 'data-solver-armed',
    holders: puzzleHolders,
    tiles: tileElements,
    checkFrame,
    checkFrames,
    verifiesCheck: verifiesCheck.source,
    submitsForm: submitsForm.source,
    neverPress: neverPress.source,
    besidePx,
    labelLength,
    ...(role === undefined ? {} : { role }),
  });

  /** Runs `use` with the page's own DevTools session, detached after. */
  const withPageSession = async <Value>(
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

  /** A fresh isolated world in one frame, for one judgment. */
  const worldOf = async ({ session, frameId }: FrameAccess): Promise<number> =>
    (
      await session.send('Page.createIsolatedWorld', {
        frameId,
        worldName,
        grantUniveralAccess: false,
      })
    ).executionContextId;

  /** Calls a page function in the frame's isolated world, with plain arguments, for a plain answer. */
  const inWorld = async <Value>(
    access: FrameAccess,
    functionDeclaration: string,
    values: readonly unknown[]
  ): Promise<Value> => {
    const executionContextId = await worldOf(access);
    const { result, exceptionDetails } = await access.session.send(
      'Runtime.callFunctionOn',
      {
        executionContextId,
        functionDeclaration,
        arguments: values.map((value) => ({ value })),
        returnByValue: true,
        awaitPromise: true,
      }
    );
    if (exceptionDetails !== undefined)
      throw new Error(`isolated world: ${exceptionDetails.text}`);
    return result.value as Value;
  };

  /**
   * Every frame of the page as DevTools reaches it: the page's own and its
   * in-process frames through the page's session (their quads are already
   * in the page's viewport), and each frame in another process through its
   * own session, offset by where its owner element's content box sits.
   * `sessions` collects the extra sessions, to detach after.
   */
  const framesOf = async (
    pageSession: Session,
    sessions: Session[]
  ): Promise<FrameAccess[]> => {
    type Tree = {
      readonly frame: { readonly id: string; readonly url: string };
      readonly childFrames?: readonly Tree[];
    };
    const flat = (tree: Tree): Tree['frame'][] => [
      tree.frame,
      ...(tree.childFrames ?? []).flatMap(flat),
    ];
    const { frameTree } = await pageSession.send('Page.getFrameTree');
    const local = flat(frameTree);
    const known = new Set(local.map(({ id }) => id));
    const accesses: FrameAccess[] = local.map(({ id, url }) => ({
      session: pageSession,
      frameId: id,
      url,
      offset: async () => ({ x: 0, y: 0 }),
    }));
    for (const frame of page.frames()) {
      if (frame === page.mainFrame()) continue;
      let session: Session;
      try {
        session = await page.context().newCDPSession(frame);
      } catch {
        // A frame in the page's own process: reached above.
        continue;
      }
      sessions.push(session);
      try {
        await session.send('DOM.getDocument', { depth: 0 });
        const { frameTree: remote } = await session.send('Page.getFrameTree');
        if (known.has(remote.frame.id)) continue;
        known.add(remote.frame.id);
        // Its owner element in the page, whose content box is the frame's viewport.
        const { backendNodeId } = await pageSession.send('DOM.getFrameOwner', {
          frameId: remote.frame.id,
        });
        accesses.push({
          session,
          frameId: remote.frame.id,
          url: remote.frame.url,
          offset: async () => {
            const { model } = await pageSession.send('DOM.getBoxModel', {
              backendNodeId,
            });
            const [x = 0, y = 0] = model.content;
            return { x, y };
          },
        });
      } catch {
        // A frame nested deeper, or gone: nothing of it is listed or pressed.
      }
    }
    return accesses;
  };

  /** Runs `use` over every frame, all sessions detached after. */
  const withFrames = <Value>(
    use: (frames: FrameAccess[], pageSession: Session) => Promise<Value>
  ): Promise<Value> =>
    withPageSession(async (pageSession) => {
      const sessions: Session[] = [];
      try {
        return await use(await framesOf(pageSession, sessions), pageSession);
      } finally {
        for (const session of sessions)
          await session.detach().catch(() => undefined);
      }
    });

  type Found = {
    readonly access: FrameAccess;
    readonly executionContextId: number;
    readonly objectId: string;
    readonly issued: Issued;
  };

  /**
   * The element a ref names, judged again in its frame's isolated world:
   * still there, and still the check's own.
   */
  const elementOf = async (
    frames: readonly FrameAccess[],
    ref: string
  ): Promise<Found | undefined> => {
    const known = issued.get(ref);
    if (!refPattern.test(ref) || known === undefined) return undefined;
    const access = frames.find(({ frameId }) => frameId === known.frameId);
    if (access === undefined) return undefined;
    try {
      const executionContextId = await worldOf(access);
      const { object } = await access.session.send('DOM.resolveNode', {
        backendNodeId: known.backendNodeId,
        executionContextId,
      });
      if (object.objectId === undefined) return undefined;
      const { result } = await access.session.send('Runtime.callFunctionOn', {
        objectId: object.objectId,
        functionDeclaration: judgeSource,
        arguments: [
          {
            value: given(
              isCheckFrame(access.url),
              known.role === 'tile' ? 'tile' : undefined
            ),
          },
        ],
        returnByValue: true,
      });
      const seen = result.value as Classified | undefined;
      if (seen === undefined || !seen.ours) return undefined;
      return {
        access,
        executionContextId,
        objectId: object.objectId,
        issued: known,
      };
    } catch {
      // A node that went away names nothing.
      return undefined;
    }
  };

  /** An element's box in the page's viewport, scrolled in first. */
  const boxOf = async (
    access: FrameAccess,
    objectId: string
  ): Promise<
    { x: number; y: number; width: number; height: number } | undefined
  > => {
    try {
      await access.session.send('DOM.scrollIntoViewIfNeeded', { objectId });
      // Read after the scroll, which may have moved the frame in the page too.
      const offset = await access.offset();
      const { quads } = await access.session.send('DOM.getContentQuads', {
        objectId,
      });
      const [quad] = quads;
      if (quad === undefined) return undefined;
      const xs = [quad[0], quad[2], quad[4], quad[6]].map(
        (value) => value ?? 0
      );
      const ys = [quad[1], quad[3], quad[5], quad[7]].map(
        (value) => value ?? 0
      );
      return {
        x: Math.min(...xs) + offset.x,
        y: Math.min(...ys) + offset.y,
        width: Math.max(...xs) - Math.min(...xs),
        height: Math.max(...ys) - Math.min(...ys),
      };
    } catch {
      return undefined;
    }
  };

  const centre = (box: {
    x: number;
    y: number;
    width: number;
    height: number;
  }): Point => ({
    x: Math.round(box.x + box.width / 2),
    y: Math.round(box.y + box.height / 2),
  });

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

  /** Waits for the page to paint once, timed in the isolated world, so the page can't stall it. */
  const painted = async (main: FrameAccess) => {
    const contextId = await worldOf(main);
    await main.session.send('Runtime.evaluate', {
      expression: `(${paintedSource})()`,
      contextId,
      awaitPromise: true,
    });
  };

  /**
   * Whether the node at `point` (the viewport's, as the press takes it) is
   * now, hit-tested by the browser through shadow roots and judged in its
   * frame's isolated world, one of the check's own controls and, when
   * `meant` is given, that control or inside it. A frame counts as the
   * check's only by the URL the browser loaded in it.
   */
  const judge = async (
    frames: readonly FrameAccess[],
    pageSession: Session,
    point: Point,
    meant: Issued | undefined
  ): Promise<boolean> => {
    try {
      const urls = new Map(frames.map(({ frameId, url }) => [frameId, url]));
      const main = frames[0];
      if (main === undefined) return false;
      // The hit test takes the document's coordinates; the press, the viewport's.
      const { cssVisualViewport } = await pageSession.send(
        'Page.getLayoutMetrics'
      );
      const { backendNodeId, frameId } = await pageSession.send(
        'DOM.getNodeForLocation',
        {
          x: Math.round(point.x + cssVisualViewport.pageX),
          y: Math.round(point.y + cssVisualViewport.pageY),
          includeUserAgentShadowDOM: false,
          ignorePointerEventsNone: false,
        }
      );
      const frameUrl = urls.get(frameId) ?? '';
      // A node in a subframe is ours only inside a check's own frame.
      if (frameId !== main.frameId && !isCheckFrame(frameUrl)) return false;
      const access = frames.find((frame) => frame.frameId === frameId);
      if (access === undefined) return false;
      const executionContextId = await worldOf(access);
      const { object } = await pageSession.send('DOM.resolveNode', {
        backendNodeId,
        executionContextId,
      });
      if (object.objectId === undefined) return false;
      // The meant control, in the same world, when it is in the same frame.
      const meantObject =
        meant !== undefined && meant.frameId === frameId
          ? (
              await pageSession.send('DOM.resolveNode', {
                backendNodeId: meant.backendNodeId,
                executionContextId,
              })
            ).object.objectId
          : undefined;
      const { result } = await pageSession.send('Runtime.callFunctionOn', {
        objectId: object.objectId,
        functionDeclaration: judgeSource,
        arguments: [
          { value: given(isCheckFrame(frameUrl)) },
          meantObject === undefined
            ? { value: null }
            : { objectId: meantObject },
        ],
        returnByValue: true,
      });
      const seen = result.value as Classified | undefined;
      if (seen === undefined || !seen.ours) return false;
      // The widget's own element is a box, not a control: only its frame is pressed.
      if (seen.role === 'widget') return false;
      if (seen.role === 'frame') {
        const { node } = await pageSession.send('DOM.describeNode', {
          backendNodeId,
        });
        // A frame is pressed only when it is the meant control's own frame, or nothing in particular is meant.
        return (
          node.frameId !== undefined &&
          isCheckFrame(urls.get(node.frameId) ?? '') &&
          (meant === undefined || meant.frameId === node.frameId || seen.armed)
        );
      }
      return meant === undefined || seen.armed;
    } catch {
      return false;
    }
  };

  /**
   * Moves the pointer to `point`, lets the page react, then presses only if
   * the node there is still the check's (and the meant one's), with
   * nothing but the press in between, on the same DevTools session.
   */
  const pressAt = async (
    frames: readonly FrameAccess[],
    pageSession: Session,
    point: Point,
    meant: Issued | undefined
  ): Promise<Acted> => {
    const main = frames[0];
    if (main === undefined) return 'missing';
    await pointer(pageSession, 'mouseMoved', point);
    await painted(main);
    if (!(await judge(frames, pageSession, point, meant))) return 'refused';
    await pointer(pageSession, 'mousePressed', point);
    await pointer(pageSession, 'mouseReleased', point);
    return 'done';
  };

  /** Reads one frame's controls in its isolated world, as DevTools node ids. */
  const readFrame = async (
    access: FrameAccess
  ): Promise<{ control: Omit<Control, 'ref'>; backendNodeId: number }[]> => {
    const executionContextId = await worldOf(access);
    const { result, exceptionDetails } = await access.session.send(
      'Runtime.callFunctionOn',
      {
        executionContextId,
        functionDeclaration: snapshotSource,
        arguments: [
          { value: given(isCheckFrame(access.url)) },
          { value: checkCandidates },
          { value: buttonCandidates },
          { value: mostPerFrame },
        ],
        returnByValue: false,
      }
    );
    if (exceptionDetails !== undefined || result.objectId === undefined)
      return [];
    const listed = (
      await access.session.send('Runtime.callFunctionOn', {
        objectId: result.objectId,
        functionDeclaration: 'function () { return this.listed; }',
        returnByValue: true,
      })
    ).result.value as Omit<Control, 'ref'>[];
    const elements = (
      await access.session.send('Runtime.callFunctionOn', {
        objectId: result.objectId,
        functionDeclaration: 'function () { return this.elements; }',
        returnByValue: false,
      })
    ).result.objectId;
    if (elements === undefined) return [];
    const { result: properties } = await access.session.send(
      'Runtime.getProperties',
      { objectId: elements, ownProperties: true }
    );
    const read: { control: Omit<Control, 'ref'>; backendNodeId: number }[] = [];
    for (const [index, control] of listed.entries()) {
      const element = properties.find(({ name }) => name === String(index))
        ?.value?.objectId;
      if (element === undefined) continue;
      const { node } = await access.session.send('DOM.describeNode', {
        objectId: element,
      });
      read.push({ control, backendNodeId: node.backendNodeId });
    }
    return read;
  };

  const snapshot = (): Promise<Snapshot> =>
    withFrames(async (frames) => {
      const controls: Control[] = [];
      const located = new Map<string, Issued>();
      for (const access of frames) {
        let read: Awaited<ReturnType<typeof readFrame>>;
        try {
          read = await readFrame(access);
        } catch {
          // A frame that went away lists nothing.
          continue;
        }
        for (const { control, backendNodeId } of read) {
          const key = `${access.frameId}/${backendNodeId}`;
          let ref = refs.get(key);
          if (ref === undefined) {
            ref = `${prefix}-${next}`;
            next += 1;
            refs.set(key, ref);
          }
          located.set(ref, {
            role: control.role,
            frameId: access.frameId,
            backendNodeId,
          });
          controls.push({ ...control, ref });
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
      for (const { ref, role } of listed) {
        const where = located.get(ref);
        if (where !== undefined) issued.set(ref, { ...where, role });
      }
      return {
        frames: frames.map(({ url }) => hostOf(url)),
        controls: listed,
      };
    });

  return {
    snapshot,
    roleOf: (ref) => issued.get(ref)?.role,
    screenshot: (ref) =>
      withFrames(async (frames, pageSession) => {
        const element = await elementOf(frames, ref);
        if (element === undefined) return undefined;
        const box = await boxOf(element.access, element.objectId);
        if (box === undefined || box.width === 0 || box.height === 0)
          return undefined;
        const main = frames[0];
        if (main === undefined) return undefined;
        // The clip is in the document's coordinates: the viewport's, plus how far it is scrolled.
        const { cssVisualViewport } = await pageSession.send(
          'Page.getLayoutMetrics'
        );
        const { data } = await pageSession.send('Page.captureScreenshot', {
          format: 'png',
          clip: {
            x: box.x + cssVisualViewport.pageX,
            y: box.y + cssVisualViewport.pageY,
            width: box.width,
            height: box.height,
            scale: 1,
          },
        });
        return data;
      }),
    click: (ref) =>
      withFrames(async (frames, pageSession) => {
        const element = await elementOf(frames, ref);
        if (element === undefined) return 'missing';
        const box = await boxOf(element.access, element.objectId);
        if (box === undefined || box.width === 0 || box.height === 0)
          return 'missing';
        return pressAt(frames, pageSession, centre(box), element.issued);
      }),
    drag: (ref, dx, dy) => {
      const role = issued.get(ref)?.role;
      if (role === undefined) return Promise.resolve('missing' as const);
      if (!draggable.has(role)) return Promise.resolve('refused' as const);
      return withFrames(async (frames, pageSession): Promise<Acted> => {
        const main = frames[0];
        const element = await elementOf(frames, ref);
        if (main === undefined || element === undefined) return 'missing';
        const box = await boxOf(element.access, element.objectId);
        if (box === undefined) return 'missing';
        // Where it may end: its check frame, else its puzzle, else its slider's track.
        const bounds = isCheckFrame(element.access.url)
          ? await (async () => {
              const { backendNodeId } = await pageSession.send(
                'DOM.getFrameOwner',
                { frameId: element.access.frameId }
              );
              const { model } = await pageSession.send('DOM.getBoxModel', {
                backendNodeId,
              });
              const [x = 0, y = 0, right = 0, , , bottom = 0] = model.content;
              return { x, y, width: right - x, height: bottom - y };
            })()
          : await (async () => {
              const { result } = await element.access.session.send(
                'Runtime.callFunctionOn',
                {
                  objectId: element.objectId,
                  functionDeclaration: boundsSource,
                  arguments: [{ value: puzzleHolders }],
                  returnByValue: false,
                }
              );
              return result.objectId === undefined
                ? undefined
                : boxOf(element.access, result.objectId);
            })();
        if (bounds === undefined) return 'missing';
        const clamp = (value: number) =>
          Math.max(-mostDrag, Math.min(mostDrag, value));
        const start = centre(box);
        const end = {
          x: Math.round(start.x + clamp(dx)),
          y: Math.round(start.y + clamp(dy)),
        };
        const inside =
          end.x >= bounds.x &&
          end.x <= bounds.x + bounds.width &&
          end.y >= bounds.y &&
          end.y <= bounds.y + bounds.height;
        if (!inside) return 'refused';
        await pointer(pageSession, 'mouseMoved', start);
        await painted(main);
        if (!(await judge(frames, pageSession, start, element.issued)))
          return 'refused';
        await pointer(pageSession, 'mousePressed', start);
        const steps = 12;
        for (let step = 1; step <= steps; step += 1)
          await pointer(pageSession, 'mouseMoved', {
            x: Math.round(start.x + ((end.x - start.x) * step) / steps),
            y: Math.round(start.y + ((end.y - start.y) * step) / steps),
          });
        await painted(main);
        // Where it ends is judged too: if it isn't the check's, it goes back and lets go where it began.
        if (!(await judge(frames, pageSession, end, undefined))) {
          await pointer(pageSession, 'mouseMoved', start);
          await pointer(pageSession, 'mouseReleased', start);
          return 'refused';
        }
        await pointer(pageSession, 'mouseReleased', end);
        return 'done';
      });
    },
    clickAt: (point) =>
      withFrames((frames, pageSession) =>
        pressAt(
          frames,
          pageSession,
          { x: Math.round(point.x), y: Math.round(point.y) },
          undefined
        )
      ),
    pageButtonWaits: () =>
      withFrames(async (frames) => {
        const main = frames[0];
        if (main === undefined) return false;
        return inWorld<boolean>(main, pageActionSource, [
          given(false),
          buttonCandidates,
          mostPerFrame,
        ]);
      }),
    tokenInField: (names) =>
      withFrames(async (frames) => {
        const main = frames[0];
        if (main === undefined) return false;
        return inWorld<boolean>(main, tokenSource, [names]);
      }),
  };
};
