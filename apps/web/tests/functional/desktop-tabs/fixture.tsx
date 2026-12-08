import {
  createLiveInterval,
  holdWhileParked,
  type PaneActivity,
  PaneActivityContext,
  usePaneShown,
} from '@components/app/split-layout/pane-activity';
import {
  MessageReadVisibilityProvider,
  useMessageReadVisibility,
} from '@notifications/components/MessageReadVisibility';
import {
  createEffect,
  createSignal,
  on,
  type ParentProps,
  untrack,
} from 'solid-js';
import { render } from 'solid-js/web';

/**
 * Views under a desktop tab's layer, as `SplitLayout` renders a parked one:
 * hidden in the same document (`visibility` and `content-visibility`, inert),
 * told through `PaneActivityContext`. The real pane primitives run in a real
 * browser; `tab-layout/tests` covers the split layout and tab manager.
 */

// A source that keeps changing, as a streamed reply does.
const [stream, setStream] = createSignal(0);
/** Work done in a parked tab that should not happen. */
const parkedWork = { renders: 0, measures: 0, ticks: 0 };

function activity(parked: () => boolean): PaneActivity {
  return {
    shown: () => !parked(),
    live: () => !parked(),
    keepMounted: () => {},
  };
}

/** A tab's layer: CSS-hidden and inert while parked, like `SplitLayer`. */
function Layer(props: ParentProps<{ name: string; parked: boolean }>) {
  return (
    <section
      data-layer={props.name}
      inert={props.parked}
      style={{
        visibility: props.parked ? 'hidden' : 'visible',
        'content-visibility': props.parked ? 'hidden' : 'visible',
      }}
    >
      <PaneActivityContext.Provider value={activity(() => props.parked)}>
        {props.children}
      </PaneActivityContext.Provider>
    </section>
  );
}

/** A view with a held leaf, a live clock, a draft, and a scroll position. */
function View() {
  const shown = usePaneShown();
  const held = holdWhileParked(stream);
  let leaf!: HTMLSpanElement;
  // The held leaf renders and measures itself on every new value it shows
  // (a view in the parked tab mounts parked, with its first value).
  createEffect(
    on(
      held,
      () => {
        leaf.getBoundingClientRect();
        if (untrack(shown)) return;
        parkedWork.renders += 1;
        parkedWork.measures += 1;
      },
      { defer: true }
    )
  );
  createLiveInterval(() => {
    if (!untrack(shown)) parkedWork.ticks += 1;
  }, 20);

  return (
    <div>
      <span ref={leaf} data-held>
        {held()}
      </span>
      <textarea aria-label="Draft" />
      <div
        data-scroller
        style={{ width: '300px', height: '200px', overflow: 'auto' }}
      >
        <div style={{ width: '300px', height: '3000px' }} />
      </div>
    </div>
  );
}

/**
 * A reply in a tab its layer says is parked, but still laid out and painted:
 * read marks must not depend on how the layer hides it.
 */
function Reply() {
  const [element, setElement] = createSignal<HTMLDivElement>();
  const visible = useMessageReadVisibility(element, () => 'reply');
  return (
    <div
      ref={setElement}
      data-reply
      data-read-visible={visible() ? 'yes' : 'no'}
      style={{ height: '96px' }}
    >
      Reply
    </div>
  );
}

function Fixture() {
  const [parked, setParked] = createSignal<'a' | 'b'>('b');
  const [replyParked, setReplyParked] = createSignal(false);
  Reflect.set(window, 'tabsFixture', {
    show: (tab: 'a' | 'b') => setParked(tab === 'a' ? 'b' : 'a'),
    stream: (count: number) => {
      for (let i = 0; i < count; i += 1) setStream((value) => value + 1);
    },
    parkedWork: () => ({ ...parkedWork }),
    parkReply: (value: boolean) => setReplyParked(value),
  });

  return (
    <main>
      <Layer name="a" parked={parked() === 'a'}>
        <View />
      </Layer>
      <Layer name="b" parked={parked() === 'b'}>
        <View />
      </Layer>
      <PaneActivityContext.Provider value={activity(replyParked)}>
        <MessageReadVisibilityProvider>
          <Reply />
        </MessageReadVisibilityProvider>
      </PaneActivityContext.Provider>
    </main>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
