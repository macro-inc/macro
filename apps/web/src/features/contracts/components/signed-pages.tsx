import { t } from '@app/lib/i18n';
import { cn } from '@ui';
import { For, Show } from 'solid-js';
import type { PdfDocument } from '../context/contracts-context';
import { findRecipient, type Packet } from '../core/packet';
import { PdfPage } from './pdf-page';
import { FilledField } from './signing-field';

/**
 * One document of a packet as it reads now: its pages, with every field
 * that has been signed or filled printed in place.
 */
export function SignedPages(props: {
  packet: Packet;
  documentId: string;
  /** The opened document, once it has loaded. */
  pdf: PdfDocument | undefined;
  /** The document could not be opened. */
  failed: boolean;
  /** Outline each page, for a page that sits on a surface of its own color. */
  outlined?: boolean;
}) {
  const pages = () =>
    Array.from({ length: props.pdf?.pageCount ?? 0 }, (_, index) => index);
  const fieldsOn = (page: number) =>
    props.packet.fields.filter(
      (field) => field.documentId === props.documentId && field.page === page
    );

  return (
    <Show
      when={props.pdf}
      fallback={
        <p role="status" class="p-8 text-sm text-ink-muted">
          {props.failed
            ? t('contracts.documentUnreadable')
            : t('contracts.loadingDocument')}
        </p>
      }
    >
      {(pdf) => (
        <For each={pages()}>
          {(page) => (
            <PdfPage
              pdf={pdf()}
              page={page}
              class={cn(
                'max-w-170 shrink-0 rounded-xl',
                props.outlined && 'border border-edge-muted'
              )}
              label={t('contracts.pageLabel', {
                page: page + 1,
                total: pdf().pageCount,
              })}
            >
              <For each={fieldsOn(page)}>
                {(field) => (
                  <Show when={findRecipient(props.packet, field.recipientId)}>
                    {(recipient) => (
                      <FilledField field={field} recipient={recipient()} />
                    )}
                  </Show>
                )}
              </For>
            </PdfPage>
          )}
        </For>
      )}
    </Show>
  );
}
