import type { ApiLabel } from '../../../generated/email/types.gen';
import { MacroError, MacroNotFoundError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { MacroEntity } from '../entity';
import type { Link } from './link';

/**
 * An email label. A free-to-construct handle: there is no single-label GET,
 * so the detail record loads lazily on first field access by listing all
 * labels and finding this one (mirroring {@link Link}).
 */
export class Label extends MacroEntity<ApiLabel> {
  protected async fetch(): Promise<ApiLabel> {
    const { labels } = unwrap(await this.client.email.listLabels());
    const label = labels.find((l) => l.id === this.id);
    if (!label) throw new MacroNotFoundError(`label ${this.id} not found`);
    return label;
  }

  /** A handle to a label by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Label {
    return new Label(client, id);
  }

  /** All labels across the user's inboxes. */
  static async list(client: MacroClient): Promise<Label[]> {
    const { labels } = unwrap(await client.email.listLabels());
    return labels.map((l) => new Label(client, l.id, l));
  }

  /** Create a user label. `inbox` defaults to the caller's primary inbox. */
  static async create(
    client: MacroClient,
    name: string,
    inbox?: Link,
  ): Promise<Label> {
    const { label } = unwrap(
      await client.email.createLabel({
        body: { label_name: name },
        headers: inbox ? { 'X-Email-Link-Id': inbox.id } : undefined,
      }),
    );
    if (!label.id) throw new MacroError('created label has no id');
    return new Label(client, label.id).withListed({ linkId: label.link_id });
  }

  /**
   * Rename a Gmail user label, preserving its assignments and visibility.
   * Returns whether Macro's catalog has caught up with the accepted change.
   * Outlook and IMAP do not support renaming labels.
   * @write
   * @openworld
   * @idempotent
   */
  async rename(name: string): Promise<{ synchronized: boolean }> {
    const inbox = await this.linkId();
    return this.mutate((client) =>
      client.email.renameLabel({
        path: { id: this.id },
        headers: { 'X-Email-Link-Id': inbox },
        body: { label_name: name },
      }),
    );
  }

  /**
   * Delete this label.
   *
   * @destructive
   * @openworld
   * @idempotent
   */
  async delete(): Promise<void> {
    // A handle from a listing or a create already knows its inbox; one made
    // by id reads it from the listing. The listing leaves out a label whose
    // delete is still pending, so a label missing from it goes without an
    // inbox, which the service reads as the primary: a repeated delete of a
    // primary-inbox label still succeeds, as it did before.
    let inbox: string | undefined;
    try {
      inbox = await this.linkId();
    } catch (error) {
      if (!(error instanceof MacroNotFoundError)) throw error;
    }

    unwrap(
      await this.client.email.deleteLabel({
        path: { id: this.id },
        headers: inbox ? { 'X-Email-Link-Id': inbox } : undefined,
      }),
    );
  }

  /** The label's display name. */
  readonly name = this.field('name');

  /** The inbox (email link) this label belongs to. */
  readonly linkId = this.field('linkId');

  /** Whether this is a system label or a user-created one. */
  readonly type = this.field('type');

  /** When the label was created. */
  readonly createdAt = this.field('createdAt');

  /** Whether the label is shown in the label list. */
  readonly labelListVisibility = this.field('labelListVisibility');

  /** Whether the label is shown in the message list. */
  readonly messageListVisibility = this.field('messageListVisibility');
}
