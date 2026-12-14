import Code from '@icon/system/regular/code.svg';
import File from '@icon/system/regular/file.svg';
import Tasks from '@icon/system/regular/list-checks.svg';
import Call from '@icon/system/regular/phone-call.svg';
import { For } from 'solid-js';
import { homepagePeople } from '../../core/homepage-demo-people';
import { TutorialWallpaper } from '../TutorialWallpaper';
import './sdk-flow.css';

const waveform = [
  4, 8, 6, 14, 24, 18, 28, 12, 7, 11, 5, 4, 8, 18, 14, 26, 32, 22, 10, 18, 9, 5,
  6, 12, 20, 12, 6, 4, 8, 5, 12, 24, 30, 16, 23, 10, 8, 14, 6, 4,
];

export function SdkFlow() {
  return (
    <figure
      class="feature-screenshot feature-screenshot--wallpaper sdk-flow"
      aria-label="A script reads a call transcript and creates meeting notes and a task."
    >
      <div class="feature-screenshot-backdrop" aria-hidden="true">
        <TutorialWallpaper tutorial="agents" />
      </div>
      <div class="sdk-flow-content">
        <div class="sdk-flow-panel sdk-recording">
          <div class="sdk-flow-label">
            <Call /> Launch sync <time>12:48</time>
          </div>
          <div class="sdk-wave" aria-hidden="true">
            <For each={waveform}>
              {(height) => <i style={{ height: `${height}px` }} />}
            </For>
          </div>
          <div class="sdk-flow-person">
            <img src={homepagePeople.julia.photo} alt="" /> Julia{' '}
            <time>08:12</time>
          </div>
          <p>
            “Let’s launch on Thursday. Teo, can you update the pricing page
            before then?”
          </p>
        </div>
        <div class="sdk-bridge">
          <svg
            viewBox="0 0 180 130"
            preserveAspectRatio="none"
            aria-hidden="true"
          >
            <path
              id="sdk-wire"
              d="M0 65H106C148 65 132 1 168 1H180 M106 65C148 65 132 129 168 129H180"
            />
            <use href="#sdk-wire" />
          </svg>
          <span>
            <Code />
            SDK
          </span>
        </div>
        <div class="sdk-results">
          <div class="sdk-flow-panel">
            <div class="sdk-flow-label">
              <File /> Docs
            </div>
            <strong>Launch notes</strong>
            <p>Launch date moved to Thursday.</p>
          </div>
          <div class="sdk-flow-panel">
            <div class="sdk-flow-label">
              <Tasks /> Tasks
            </div>
            <strong>Update the pricing page</strong>
            <div class="sdk-flow-person">
              <img src={homepagePeople.teo.photo} alt="" /> Teo
            </div>
          </div>
        </div>
      </div>
    </figure>
  );
}
