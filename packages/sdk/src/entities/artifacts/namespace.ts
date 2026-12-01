import type { MacroClient } from '../../utils/client';
import type { Project } from '../projects/project';
import { Artifact, type ArtifactPageOptions } from './artifact';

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
 * uses) and add your own styles after it. It styles plain elements (body,
 * headings, buttons, inputs, selects, tables) and adds classes: layout
 * `page`, `content`, `stack`, `cluster`, `spread`, `grid`, `split`, a sticky
 * top `bar` with `.actions`; surfaces `card`, `inset`, `menu`; lists `list`
 * (`divided`) of `row`s with `.meta`; buttons `primary`, `accent`, `ghost`,
 * `danger`, `sm`, `icon`; `tabs` (`aria-selected`), `chip` (a filter chip is a
 * `button.chip` with `aria-pressed`), `badge` (`accent`, `success`,
 * `warning`, `failure`, `tone` with `--tone`), `field`, `avatar`, `dot`; data
 * `metric` (`.value`, `.label`), `progress`; states `empty`, `notice`,
 * `skeleton`, `toast`; charts `chart` on an svg (`.mark`, `.line`, `.area`,
 * `.gridline`), `legend`, and `series-1` to `series-8` setting `--series`.
 * Take every color from the viewer's theme tokens, which follow light and
 * dark mode with or without the stylesheet: `var(--color-ink)`,
 * `--color-ink-muted`, `--color-ink-subtle`, `--color-page`,
 * `--color-panel`, `--color-edge-muted`, `--color-accent`, `--color-success`,
 * `--color-warning`, `--color-failure`, and the palette `--color-red` …
 * `--color-pink`. Never hard-code colors.
 *
 * A page that keeps data of its own publishes with `database: true`: the
 * artifact gets a database owned by its owner, which everyone who can open
 * the artifact reads and everyone who can use it changes rows of. Data from a
 * connected app (Stripe, PostHog …) never goes through the page: write a
 * routine the owner owns whose code step reads the app and writes the rows
 * into `artifact.database()`, on a schedule, and have the page read that
 * database. A part of the page written in words comes from an agent step in
 * the same routine, writing its text into the database. Never bake what the
 * routine fetched into the page's files instead.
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
}
