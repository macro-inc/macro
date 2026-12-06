import { createSignal } from 'solid-js';

/**
 * How far above the mobile dock the phone's persistent prompts and reminders
 * reach once they settle, in px; 0 while none shows. `ToastRegion` sets it
 * once per show or hide, never per animation frame, so a page that reads it
 * to leave room under its last rows restyles only itself, and only then.
 */
export const [mobilePromptReach, setMobilePromptReach] = createSignal(0);
