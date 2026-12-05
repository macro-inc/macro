import { SidePanel } from '@components/app/side-panel';
import {
  createContext,
  createSignal,
  type ParentProps,
  type Signal,
  useContext,
} from 'solid-js';

const RecordingPartContext = createContext<Signal<number>>();

/**
 * Own details state for both recording hosts, and which part of a recording
 * that was stopped and resumed plays: the player switches it, and the
 * header's Download saves it.
 */
export function CallRecordingRoot(props: ParentProps<{ callId: string }>) {
  const partPosition = createSignal(0);
  return (
    <SidePanel.Root floating persistKey={`call:${props.callId}`}>
      <RecordingPartContext.Provider value={partPosition}>
        {props.children}
      </RecordingPartContext.Provider>
    </SidePanel.Root>
  );
}

/** The position, among its playable parts, of the part that plays. */
export function useRecordingPartPosition(): Signal<number> {
  const position = useContext(RecordingPartContext);
  if (!position)
    throw new Error('useRecordingPartPosition needs a CallRecordingRoot');
  return position;
}
