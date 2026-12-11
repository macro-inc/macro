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
 * own files: no CDN, no network, no forms, no popups. Ship libraries, styles,
 * fonts and data as files, and reference them with relative URLs
 * (`css/site.css`, never `/css/site.css`). `index.html` is required; file
 * paths use only letters, digits, `.`, `_`, `-`, `~` and `/`. Never write
 * workspace data (emails, tasks, records, people) into a page's files:
 * everyone who can open it reads them, in every version. A new artifact is
 * shared with nobody; link the user to it with `webUrl()`.
 */
export class ArtifactNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to an artifact by document id. Details load on first access. */
  byId(id: string): Artifact {
    return Artifact.byId(this.client, id);
  }

  /**
   * Create an artifact with its first version, shared with nobody.
   *
   * @experimental enable-artifacts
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
