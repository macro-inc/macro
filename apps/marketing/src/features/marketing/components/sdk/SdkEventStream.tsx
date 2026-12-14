import Replay from '@icon/system/regular/arrow-counter-clockwise.svg';
import Chat from '@icon/system/regular/chats-circle.svg';
import Mail from '@icon/system/regular/envelope.svg';
import Task from '@icon/system/regular/list-checks.svg';
import Terminal from '@icon/system/regular/terminal-window.svg';
import { For, onCleanup, onMount } from 'solid-js';
import { TutorialWallpaper } from '../TutorialWallpaper';
import './sdk-event-stream.css';

const events = [
  {
    time: '10:43:17',
    icon: Mail,
    label: 'Email received',
    detail: 'Northpeak can’t sign in',
  },
  {
    time: '10:43:18',
    icon: Task,
    label: 'Task created',
    detail: 'Investigate login issue',
  },
  { time: '10:43:19', icon: Chat, label: 'Message posted', detail: '#support' },
];

export function SdkEventStream() {
  let log!: HTMLOListElement;

  function play() {
    const reduced = window.matchMedia(
      '(prefers-reduced-motion: reduce)'
    ).matches;
    for (const [index, row] of Array.from(log.children).entries()) {
      for (const animation of row.getAnimations()) animation.cancel();
      row.animate(
        [
          { opacity: 0, transform: reduced ? 'none' : 'translateY(7px)' },
          { opacity: 1, transform: 'none' },
        ],
        {
          delay: index * 530,
          duration: 280,
          fill: 'backwards',
          easing: 'ease-out',
        }
      );
    }
  }

  onMount(() => {
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (entry.intersectionRatio < 0.45) return;
        observer.disconnect();
        play();
      },
      { threshold: 0.45 }
    );
    observer.observe(log);
    onCleanup(() => observer.disconnect());
  });

  return (
    <figure
      class="feature-screenshot feature-screenshot--wallpaper sdk-stream"
      aria-label="A support email triggers a task and a message in #support"
    >
      <div class="feature-screenshot-backdrop" aria-hidden="true">
        <TutorialWallpaper tutorial="agents" />
      </div>
      <div class="sdk-stream-window">
        <div class="sdk-stream-bar">
          <Terminal aria-hidden="true" />
          <span>support.ts</span>
          <button
            type="button"
            onClick={play}
            aria-label="Replay event stream"
            title="Replay event stream"
          >
            <Replay aria-hidden="true" />
          </button>
        </div>
        <ol ref={log}>
          <For each={events}>
            {(event) => (
              <li>
                <time>{event.time}</time>
                <span>
                  <event.icon aria-hidden="true" />
                  {event.label}
                </span>
                <strong>{event.detail}</strong>
              </li>
            )}
          </For>
        </ol>
      </div>
    </figure>
  );
}
