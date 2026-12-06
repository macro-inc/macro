import { t } from '@app/lib/i18n';
import { mintCloneToken } from '@queries/team-agents/clone-brain';
import { type Accessor, createEffect, createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import {
  type CloneBrainState,
  cloneCommand,
  minutesLeft,
  settle,
} from '../core/clone-brain';

/** How often a copied item recounts its minutes. */
const TICK_MS = 15_000;
/** Stands in for the minutes left when sizing the item: two digits. */
const WIDEST_MINUTES = 99;

export type CloneBrainAgent = { userId: string; name: string };

/**
 * Put `text` on the clipboard. The text is still being fetched: Safari
 * allows a write only within the click, so the write starts now with a
 * promise of it where the browser supports that.
 */
async function writeClipboard(text: Promise<string>): Promise<void> {
  if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
    try {
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/plain': text.then(
            (value) => new Blob([value], { type: 'text/plain' })
          ),
        }),
      ]);
      return;
    } catch {
      // A browser that won't take a promised item: try plain text. A mint
      // that failed fails the copy either way.
      await text;
    }
  }
  await navigator.clipboard.writeText(await text);
}

/**
 * Clone brain: mints a single-use, read-only clone token for the agent's
 * repo and copies the `git clone` command, then says until when it works.
 * The item shows its own state; there is no toast.
 */
export function createCloneBrain(
  agent: Accessor<CloneBrainAgent>,
  clipboard: (text: Promise<string>) => Promise<void> = writeClipboard
) {
  const [state, setState] = createSignal<CloneBrainState>({ kind: 'idle' });
  const [now, setNow] = createSignal(Date.now());

  createEffect(() => {
    if (state().kind !== 'copied') return;
    const timer = setInterval(() => {
      const tick = Date.now();
      setNow(tick);
      setState((current) => settle(current, tick));
    }, TICK_MS);
    onCleanup(() => clearInterval(timer));
  });

  const copy = async () => {
    if (state().kind === 'copying') return;
    const { userId, name } = agent();
    setState({ kind: 'copying' });
    const token = mintCloneToken(userId);
    // Both settle before the state does: the copy fails if either does.
    const copied = await Promise.allSettled([
      token,
      clipboard(token.then((minted) => cloneCommand(minted.cloneUrl, name))),
    ]);
    const [minted, written] = copied;
    if (minted.status === 'rejected' || written.status === 'rejected') {
      setState({ kind: 'failed' });
      return;
    }
    // Counted on this clock from how long the server gives it, so a clock
    // that is off doesn't change how long the item says it works.
    const now = Date.now();
    setNow(now);
    setState({
      kind: 'copied',
      expiresAt: now + minted.value.expiresInSeconds * 1000,
    });
  };

  const label = () =>
    match(state())
      .with({ kind: 'idle' }, () => t('teamAgents.cloneBrain'))
      .with({ kind: 'copying' }, () => t('teamAgents.cloneBrainCopying'))
      .with({ kind: 'copied' }, (copied) =>
        t('teamAgents.cloneBrainCopied', {
          minutes: minutesLeft(copied.expiresAt, now()),
        })
      )
      .with({ kind: 'failed' }, () => t('teamAgents.cloneBrainFailed'))
      .exhaustive();

  /**
   * Every label the item can show, its minutes at two digits: the item is
   * as wide as the widest, so the menu doesn't resize as its state changes.
   */
  const labels = () => [
    t('teamAgents.cloneBrain'),
    t('teamAgents.cloneBrainCopying'),
    t('teamAgents.cloneBrainCopied', { minutes: WIDEST_MINUTES }),
    t('teamAgents.cloneBrainFailed'),
  ];

  return { state, label, labels, copy };
}
