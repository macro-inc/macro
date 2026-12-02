// The real screen session and controls over a stand-in transport that draws
// the agent's browser; `AgentScreenScope` as the sidebar uses it.
import { ok } from 'neverthrow';
import { createSignal, type JSX } from 'solid-js';
import type { ScreenCapabilities } from '../../../agent-screen/context/screen-context';
import { createScreenInput } from '../../../agent-screen/primitives/screen-input';
import { createScreenSession } from '../../../agent-screen/primitives/screen-session';
import { createTakeOverPrompt } from '../../../agent-screen/primitives/take-over-prompt';
import type { AgentScreenModel } from '../../../agent-screen/views/shared/agent-screen-model';
import { AGENT_NAME } from './data';

function drawGuest(element: HTMLElement) {
  const guest = document.createElement('div');
  element.append(guest);
  const bars = [38, 42, 40, 48, 45, 92, 55, 58]
    .map(
      (height, index) =>
        `<div style="flex:1;height:${height * 3}px;background:${index === 5 ? '#f90' : '#8bb8e8'};border-radius:4px 4px 0 0"></div>`
    )
    .join('');
  guest.innerHTML = `
    <div style="width:1280px;height:800px;background:#fff;font:20px sans-serif;color:#222;display:flex;flex-direction:column">
      <div style="height:56px;background:#f3f3f3;border-bottom:1px solid #ddd;display:flex;align-items:center;padding:0 20px;gap:12px">
        <span style="flex:1;height:32px;border-radius:16px;background:#fff;border:1px solid #ddd;padding:4px 16px">console.aws.amazon.com/cost-management</span>
      </div>
      <div style="padding:40px 60px">
        <h1 style="font-size:34px;margin:0 0 24px">Cost Explorer</h1>
        <div style="display:flex;align-items:flex-end;gap:24px;height:320px">${bars}</div>
      </div>
    </div>`;
}

const capabilities: ScreenCapabilities = {
  requestTicket: async () =>
    ok({ socketUrl: 'wss://screen.test/ws?ticket=t1', expiresAt: '' }),
  transport: () => ({
    kind: 'vnc',
    connect: async (element, _ticket, handlers) => {
      drawGuest(element);
      setTimeout(() => {
        handlers.onFrameSize({ width: 1280, height: 800 });
        handlers.onState({
          driver: null,
          agentHeld: true,
          waking: false,
          transport: 'vnc',
          viewers: 1,
        });
      });
      return {
        sendInput: () => {},
        takeOver: () =>
          setTimeout(() =>
            handlers.onState({
              driver: { name: 'Wolf', isYou: true },
              agentHeld: true,
              waking: false,
              transport: 'vnc',
              viewers: 1,
              drivingHere: true,
              leaseId: 'fixture-drive',
            })
          ),
        handBack: () =>
          setTimeout(() =>
            handlers.onState({
              driver: null,
              agentHeld: false,
              waking: false,
              transport: 'vnc',
              viewers: 1,
              drivingHere: false,
              leaseId: null,
            })
          ),
        stop: () => setTimeout(() => handlers.onEnded('stopped')),
        close: () => {},
      };
    },
  }),
};

export function AgentScreenScope(props: {
  harnessId: string;
  traceName: string;
  children: (model: AgentScreenModel) => JSX.Element;
}) {
  const session = createScreenSession({
    harnessId: props.harnessId,
    canDrive: () => true,
    accessKnown: () => true,
    transport: () => 'vnc',
    capabilities,
  });
  const takeOverPrompt = createTakeOverPrompt({
    offers: session.offersTakeOver,
    takeOver: () => session.takeOver(),
  });
  const [size, setSize] = createSignal({ width: 0, height: 0 });
  const input = createScreenInput({
    frame: () => session.store.frame,
    container: size,
    rotation: () => 0,
    sendsInput: session.drivingMe,
    send: (event) => session.sendInput(event),
    onHandBackHold: () => session.handBack(null),
    isMac: false,
    offersTakeOver: session.offersTakeOver,
    onWatcherInput: () => takeOverPrompt.request(),
  });
  return props.children({
    harnessId: props.harnessId,
    agentName: () => AGENT_NAME,
    canDrive: () => true,
    session,
    input,
    takeOverPrompt,
    setContainerSize: setSize,
    driverName: () => session.store.server?.driver?.name ?? undefined,
    retry: () => session.retry(),
    close: undefined,
    turnOn: () => undefined,
  });
}
