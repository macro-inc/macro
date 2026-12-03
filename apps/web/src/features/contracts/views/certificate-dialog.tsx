import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createSignal, on } from 'solid-js';
import { CertificateViewer } from '../components/certificate-viewer';
import { useContractsContext } from '../context/contracts-context';
import type { Packet } from '../core/packet';

/** The packet's audit certificate, with its log checked against itself. */
export function CertificateDialog(props: {
  packet: Packet;
  onClose: () => void;
}) {
  const context = useContractsContext();
  // Unknown until the log has been checked against its own hash chain, and
  // left unknown when the check could not be made.
  const [intact, setIntact] = createSignal<boolean>();

  async function verify(packet: Packet) {
    const result = await context.verifyLog(packet);
    if (packet === props.packet) setIntact(result);
  }
  createEffect(
    on(
      () => props.packet,
      (packet) => fireAndForget(verify(packet), 'contracts.verify-log')
    )
  );

  return (
    <CertificateViewer
      packet={props.packet}
      intact={intact()}
      onClose={props.onClose}
    />
  );
}
