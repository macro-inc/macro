import { t } from '@app/lib/i18n';
import { MobileHeader } from '@components/app/mobile-header/mobile-header';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { Key } from '@solid-primitives/keyed';
import { Dialog } from '@ui';
import { createMemo, createSignal, Match, Show, Switch } from 'solid-js';
import { PacketStatusPill } from '../../components/packet-status-pill';
import { SignerProgress } from '../../components/signer-progress';
import { useContractsContext } from '../../context/contracts-context';
import { allRows } from '../../core/packet-row';
import { DocumentDialog } from '../shared/document-dialog';
import { createPacketActions } from '../shared/packet-actions';
import { PacketSummary } from '../shared/packet-summary';

/**
 * Contracts on a phone or tablet: every packet in one list, with its summary
 * in a sheet. Creating packets and placing fields are desk work.
 */
export function MobileContractsWorkspace() {
  const context = useContractsContext();
  const actions = createPacketActions(context);
  const [selectedId, setSelectedId] = createSignal<string>();
  const [viewingId, setViewingId] = createSignal<string>();
  const rows = createMemo(() => allRows(context.packets(), context.now()));
  const selected = () => rows().find((row) => row.packet.id === selectedId());

  /** Open a packet's sheet, and start loading its signature images. */
  function openPacket(packetId: string) {
    setSelectedId(packetId);
    fireAndForget(context.loadPacket(packetId), 'contracts.load-packet');
  }

  /** Show a document once its packet's signatures are there to draw. */
  async function viewDocument(packetId: string, documentId: string) {
    const whole = await context.loadPacket(packetId);
    if (whole.isErr()) {
      toast.failure(t('contracts.packetLoadFailed'));
      return;
    }
    // The sheet may have closed while the packet was on its way.
    if (selectedId() === packetId) setViewingId(documentId);
  }

  return (
    <>
      <MobileHeader>
        <MobileHeader.Title label={t('nav.contracts')} />
      </MobileHeader>

      <div class="flex h-full flex-col gap-2 overflow-auto px-(--mobile-chrome-gutter) pt-(--mobile-content-inset-top) pb-(--mobile-content-inset-bottom)">
        <Switch>
          <Match when={context.loading()}>
            <p role="status" class="p-6 text-center text-sm text-ink-muted">
              {t('contracts.loadingPackets')}
            </p>
          </Match>
          <Match when={context.loadFailed()}>
            <p role="alert" class="p-6 text-center text-sm text-failure-ink">
              {t('contracts.loadFailed')}
            </p>
          </Match>
          <Match when={rows().length === 0}>
            <p class="p-6 text-center text-sm text-ink-muted">
              {t('contracts.mobileEmpty')}
            </p>
          </Match>
          <Match when={true}>
            <Show when={context.packetsCapped()}>
              <p class="rounded-lg bg-ink/5 px-3 py-2 text-xs text-ink-muted">
                {t('contracts.packetsCapped')}
              </p>
            </Show>
            <ul class="flex flex-col">
              {/* Keyed on the id: a refresh replaces the rows' objects, and
                  a row being pressed stays mounted through it. */}
              <Key each={rows()} by={(row) => row.packet.id}>
                {(row) => (
                  <li>
                    <button
                      type="button"
                      class="flex min-h-14 w-full flex-col justify-center gap-1 border-b border-edge-muted/60 py-2 text-left"
                      onClick={() => openPacket(row().packet.id)}
                    >
                      <span class="flex items-center gap-2">
                        <span class="min-w-0 flex-1 truncate font-medium">
                          {row().packet.title}
                        </span>
                        <PacketStatusPill
                          status={row().status}
                          offline={
                            row().packet.statusOverride?.tag === 'offline'
                          }
                        />
                      </span>
                      <SignerProgress
                        status={row().status}
                        progress={row().progress}
                      />
                    </button>
                  </li>
                )}
              </Key>
            </ul>
          </Match>
        </Switch>
      </div>

      <Show when={selectedId()} keyed>
        {(_id) => (
          <Show when={selected()}>
            {(row) => (
              <Dialog
                open
                onOpenChange={(open) => {
                  if (open) return;
                  setViewingId(undefined);
                  setSelectedId(undefined);
                }}
                position="center"
                class="p-4"
              >
                <Dialog.Title class="pb-3 text-base font-semibold">
                  {row().packet.title}
                </Dialog.Title>
                <PacketSummary
                  row={row()}
                  onOpenDocument={(opened, documentId) =>
                    fireAndForget(
                      viewDocument(opened.id, documentId),
                      'contracts.view-document'
                    )
                  }
                  onSign={(recipient) =>
                    fireAndForget(
                      actions.openSigning(row().packet, recipient),
                      'contracts.sign-now'
                    )
                  }
                  onCopyLink={(recipient) =>
                    fireAndForget(
                      actions.copySigningLink(row().packet, recipient),
                      'contracts.copy-link'
                    )
                  }
                />
                {/* Under the sheet's owner, so closing the document returns
                    to the packet instead of closing both. */}
                <Show when={viewingId()} keyed>
                  {(documentId) => (
                    <DocumentDialog
                      packet={row().packet}
                      documentId={documentId}
                      onClose={() => setViewingId(undefined)}
                    />
                  )}
                </Show>
              </Dialog>
            )}
          </Show>
        )}
      </Show>
    </>
  );
}
