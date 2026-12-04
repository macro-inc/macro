// The part of noVNC's RFB client the vnc transport uses. noVNC ships no types
// for its package entry (`@novnc/novnc` → `core/rfb.js`).
declare module '@novnc/novnc' {
  export type RfbOptions = { shared?: boolean };

  /** The WebSocket-shaped object noVNC accepts in place of a URL. */
  export type RfbChannel = {
    binaryType: BinaryType;
    readonly protocol: string;
    readonly readyState: number;
    onopen: ((event: Event) => void) | null;
    onmessage: ((event: MessageEvent) => void) | null;
    onclose: ((event: CloseEvent) => void) | null;
    onerror: ((event: Event) => void) | null;
    send(data: ArrayBufferLike | ArrayBufferView): void;
    close(): void;
  };

  export default class RFB extends EventTarget {
    constructor(target: Element, channel: RfbChannel, options?: RfbOptions);
    viewOnly: boolean;
    focusOnClick: boolean;
    clipViewport: boolean;
    scaleViewport: boolean;
    resizeSession: boolean;
    showDotCursor: boolean;
    qualityLevel: number;
    compressionLevel: number;
    disconnect(): void;
    /** noVNC 1.7 internals used to observe the first completed update. */
    _framebufferUpdate(): boolean;
    /** Reads a ServerCutText; view-only, it drops the text unannounced. */
    _handleServerCutText(): boolean;
    _viewOnly: boolean;
    _handleDataRect(): boolean;
    _FBU: { width: number; height: number };
    _display: { flush(): Promise<void> };
  }
}

// A module bundled into one inline script by `scripts/sandboxed-frame-bundle.ts`.
declare module 'virtual:sandboxed-frame/*' {
  const code: string;
  export default code;
}
