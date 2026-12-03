import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Project } from '../projects/project';
import {
  Artifact,
  type ArtifactGalleryEntry,
  type ArtifactPageOptions,
} from './artifact';

/**
 * Artifacts: HTML pages you write and publish as Macro items, with their CSS,
 * scripts, images and fonts. Each save is a version, live at once.
 *
 * @routing Use when building, publishing or changing a web page, interactive view or small tool as a Macro item; not documents, canvases or spreadsheets.
 *
 * @agent
 * Read an artifact's files before changing it, then publish every file of the
 * new version. A page runs on an origin of its own and reaches nothing but its
 * own files and Macro: no CDN, no other network, no forms, no popups. Ship
 * libraries, styles, fonts and data as files, and reference them with
 * relative URLs (`css/site.css`, never `/css/site.css`). `index.html` is
 * required; file paths use only letters, digits, `.`, `_`, `-`, `~` and
 * `/`. Never write workspace data (emails, tasks, records, people) into a
 * page's files: everyone who can open it reads them, in every version. Link
 * the user to it with `webUrl()`.
 *
 * A new artifact starts shared with the conversation it was made in: made in
 * a channel, its members can use it; made in a private chat, only its owner
 * can open it. Share it further like any document (`shareWithChannel`,
 * `updateSharePermissions`) only when the user asks. The levels mean: view
 * runs the page and reads; use (the comment level) also changes rows of its
 * own database; edit also publishes new versions. A public link is the
 * owner's to turn on, in Macro, and only when their team allows public
 * artifact links; never turn one on yourself. After publishing, tell the user
 * what to do next in Macro: allow the page to act as them when it asks, and
 * approve each shared read it declares, which only they can do.
 *
 * In the page, `window.macro` is this SDK acting as the person viewing it:
 * `await macro.ready`, then call it as usual, e.g.
 * `(await macro.databases.byId(id).read('SELECT …')).result`. Each viewer
 * sees only what they can already open, after allowing the page once; that
 * includes the owner, so read the owner's own data this way, not through a
 * shared read. Changes need a click or key press in the page. `macro.viewer`
 * is `{ signedIn, level, canChange, consented }`; `macro.refusal(error)` is
 * the refusal behind a failed call (`{ code, message, entity? }`, codes such
 * as `consent_required`, `no_access`, `read_only`, `waiting_for_approval`).
 * The person can present a page full screen from Macro; `macro.presenting`
 * (with `macro.onPresentingChange`) says when, so a page made to be
 * presented, such as one that steps through slides, can fill the screen and
 * hide its editing controls. A page never enters full screen itself.
 *
 * A person can show a page live on their Home as a widget, and a document can
 * embed one; both pass the props the version declares, which the page reads
 * as `macro.props` (with `macro.onPropsChange`), and may open one of its
 * scenes. Home fits a widget to its content, at most 480px tall (240px on a
 * phone), so a page or scene made to be a widget is compact: size it by its
 * content, never by the viewport (no `vh` units, no `height: 100%` on the
 * body), lead with what matters most, and read it without scrolling. Only the
 * person adds a widget, from Macro; you never can.
 *
 * A read declared in `shared` shows a saved question's rows to viewers who
 * cannot open its database, and to public visitors. Read it with
 * `await macro.shared(name)`, which resolves to
 * `{ result, sharedBy: { name }, refreshedAt, frozen }`; nothing is shared
 * until the owner approves it in Macro, and an agent never can. Fall back to
 * it when the viewer's own read is refused, and show the refusal otherwise.
 *
 * To look like Macro, put `<link rel="stylesheet" href="/__macro/styles/1.css">`
 * first in `<head>` (Macro serves it; it is the one absolute URL a page
 * uses), build the page from its classes, and add styles of your own only for
 * layout they don't cover. It styles plain elements (body, headings, buttons,
 * inputs, selects, tables) and adds classes: layout `page`, `content`,
 * `stack`, `cluster`, `spread`, `grid`, `split`, a sticky top `bar` with
 * `.actions`; surfaces `card` (with a `<header>`), `inset`, `menu`; lists
 * `list` (`divided`) of `row`s with `.meta`; buttons `primary`, `accent`,
 * `ghost`, `danger`, `sm`, `icon`; `tabs` (`aria-selected`), `chip` (a filter
 * chip is a `button.chip` with `aria-pressed`), `badge` (`accent`,
 * `success`, `warning`, `failure`, `tone` with `--tone` or a series class),
 * `field`, `avatar`, `dot`; data `stats` (a row of `metric`s with `.value`,
 * `.label`, `.caption`), `progress`, `bars` (a bar list: rows of `.name`,
 * `.progress` and `.value` that share columns; `divided`; a row without a bar
 * is a legend row), `num`; states `empty`, `notice`, `skeleton`, `toast`;
 * charts `chart` on an svg (`.mark` fills, `.line`, `.area`, `.arc` for
 * stroked donut segments over an `.arc.track` ring, `.gridline`, `.track`),
 * `legend`; a `card flush` holds a `<header>` and an edge-to-edge `table`;
 * colors
 * `series-1` to `series-8` (on an element or its parent; colors its `dot`,
 * `progress`, `badge tone` and chart marks), `status-not-started` …
 * `status-canceled`, `priority-urgent`, `priority-high`, `priority-medium`,
 * `priority-low`, `success`, `warning`, `failure`.
 *
 * Rules that keep a page looking like the app:
 * - Macro shows the artifact's name, version and Share above the page. Start
 *   with the content: no page title, "Updated …" line or logo of your own.
 *   Use a `bar` only for the page's own controls (tabs, filters, refresh).
 * - One level of surface. Sections are `card`s; what is inside a card is
 *   never another card, nor a box with its own border, background or shadow.
 *   Lists inside are `list divided`, `bars` or a `table`.
 * - A card's `<header>` holds an `h3` and at most a `.subtle` note beside it.
 *   Say what a control does on the control, not in a hint like "Click to
 *   filter".
 * - Color means one thing, the same everywhere. Categories take `series-1`,
 *   `series-2` … in a fixed order, so one category has one color in every
 *   chart, legend and list on the page; status, priority and outcome take
 *   their own classes. A chart with one series takes no series class. All
 *   other text stays ink.
 * - Numbers sit in their own right-aligned column (`.value`, a table cell,
 *   `num`), one number per cell. A breakdown goes in another column or the
 *   row's tooltip, not in parentheses after the number.
 * - Body text stays at the sheet's 14px; weights 400, 500 and 600 only; no
 *   gradients, shadows or emoji.
 *
 * ```html
 * <section class="card">
 *   <header><h3>Issues by project</h3><span class="subtle">14 projects</span></header>
 *   <ul class="bars">
 *     <li class="series-1"><span class="name"><span class="dot"></span>Integrations</span>
 *       <span class="progress"><span style="width: 100%"></span></span><span class="value">6</span></li>
 *     <li class="series-2"><span class="name"><span class="dot"></span>Mobile</span>
 *       <span class="progress"><span style="width: 33%"></span></span><span class="value">2</span></li>
 *   </ul>
 * </section>
 * ```
 *
 * Take every other color from the viewer's theme tokens, which follow light
 * and dark mode with or without the stylesheet: `var(--color-ink)`,
 * `--color-ink-muted`, `--color-ink-subtle`, `--color-page`,
 * `--color-panel`, `--color-edge-muted`, `--color-accent`, `--color-success`,
 * `--color-warning`, `--color-failure`, `--color-priority-urgent`, and the
 * palette `--color-red` … `--color-pink`. Never hard-code colors.
 *
 * A page that keeps data of its own publishes with `database: true`: the
 * artifact gets a database owned by its owner, which everyone who can open
 * the artifact reads and everyone who can use it changes rows of. Data from a
 * connected app (Stripe, PostHog …) never goes through the page: write a
 * routine the owner owns whose code step reads the app and writes the rows
 * into `artifact.database()`, on a schedule, and have the page read that
 * database. A part of the page written in words comes from an agent step in
 * the same routine, writing its text into the database. Never bake what the
 * routine fetched into the page's files instead. To keep that data current
 * when someone opens the page, write the routine first, publish with
 * `refresh: { feed: { routine } }`, and have the page call
 * `await macro.refresh('feed')` on load, then read the database again: the
 * routine runs, as its owner, at most once per `gapSeconds` (300 by
 * default), only after the owner approves it, and the page passes it
 * nothing.
 *
 * A database backs one artifact: give a new artifact `database: true` or a
 * database made for it, never one found in the workspace, which another
 * artifact may already keep (the save is refused). Build a page a routine
 * feeds in three programs, so a failure in one never makes you write another
 * again: create its database (`macro.databases.create`) and add every
 * column in one `applyOps` batch (columns added at once with `Promise.all`
 * conflict); create the routine that writes into it and start its first
 * run with `routine.execute()`, never a copy of the routine's code (it
 * returns before the run ends, so rows may still be arriving); then
 * publish the page with that `database`, `refresh` and its files.
 *
 * The artifact stands for its own database and the routines that feed or
 * refresh it, as a form stands for its database. When you present what you
 * built, present one card, the artifact's (`{ type: 'document', id }`);
 * never cards for its database or those routines: its card already says when
 * its data was last refreshed, and they open from its side panel. Keep
 * addressing them by id as usual.
 *
 * Before writing a page from scratch, look in the team gallery
 * (`gallery()`) for one that already does most of the job, and `remix()` it:
 * the remix is the user's own, private, with the original's files and an
 * empty copy of its database. Listing an artifact in the gallery shares it
 * with the owner's team, so only its owner does that, in Macro.
 */
export class ArtifactNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to an artifact by document id. Details load on first access. */
  byId(id: string): Artifact {
    return Artifact.byId(this.client, id);
  }

  /**
   * Create an artifact with its first version, shared with the channel it
   * was made in, if any.
   *
   * @write
   */
  create(
    opts: ArtifactPageOptions & {
      /** The artifact's name. */
      name: string;
      /** The folder to file it in. */
      project?: Project;
    },
  ): Promise<Artifact> {
    return Artifact.create(this.client, opts);
  }

  /**
   * The team gallery: artifacts teammates listed for the team to open and
   * remix, most recently saved first; empty for someone on no team. Remix
   * one with `entry.artifact.remix()`.
   *
   * @readonly
   */
  async gallery(): Promise<ArtifactGalleryEntry[]> {
    const { artifacts } = unwrap(
      await this.client.storage.getArtifactGallery(),
    );
    return artifacts.map((entry) =>
      Artifact.fromGalleryEntry(this.client, entry),
    );
  }
}
