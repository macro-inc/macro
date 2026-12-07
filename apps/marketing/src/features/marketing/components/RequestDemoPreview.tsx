import { createSignal, For, Match, Show, Switch } from 'solid-js';
import './request-demo-preview.css';

const reasons = ['Bring my tools into one workspace', 'Manage clients, deals, and follow-ups', 'Automate work with AI agents', 'Get help with my current Macro setup', 'Just exploring'];
const sizes = ['Just me', '2–4', '5–10', '11–50', '51+'];
const bookingReasons = new Set(reasons.slice(0, 3));
const bookingSizes = new Set(sizes.slice(2));
const timeFormat = new Intl.DateTimeFormat(undefined, {hour:'numeric',minute:'2-digit',timeZoneName:'short'});
const dayFormat = new Intl.DateTimeFormat(undefined, {weekday:'short',month:'short',day:'numeric'});

function sampleDays() {
  const days: Date[] = [];
  const next = new Date();
  next.setHours(10, 0, 0, 0);
  while (days.length < 5) {
    next.setDate(next.getDate() + 1);
    if (next.getDay() !== 0 && next.getDay() !== 6) days.push(new Date(next));
  }
  return days;
}

export function RequestDemoPreview() {
  const [email, setEmail] = createSignal('');
  const [reason, setReason] = createSignal('');
  const [size, setSize] = createSignal('');
  const [step, setStep] = createSignal<'request'|'received'|'time'|'attendee'|'booked'>('request');
  const days = sampleDays();
  const [day, setDay] = createSignal(days[0]);
  const [slot, setSlot] = createSignal<Date>();
  let scroll: HTMLDivElement | undefined;
  let heading: HTMLHeadingElement | undefined;
  function advance(next: ReturnType<typeof step>) {
    setStep(next);
    scroll?.scrollTo(0,0);
    queueMicrotask(() => heading?.focus({preventScroll:true}));
  }

  function submitRequest(event: SubmitEvent) {
    event.preventDefault();
    // Preview fixture only. No DNS queries, applicant details, or reservations leave this browser.
    const domain = /^[^\s@]+@([^\s@]+)$/.exec(email().trim())?.[1].toLowerCase();
    const qualified = domain === 'macro.com' && bookingReasons.has(reason()) && bookingSizes.has(size());
    advance(qualified ? 'time' : 'received');
  }
  return <div ref={scroll} class="request-demo-flow">
    <Switch>
      <Match when={step()==='request'}>
        <form class="request-demo-body" onSubmit={submitRequest}>
          <h2>Request a demo</h2>
          <label class="request-demo-field">Work email<input type="text" inputmode="email" autocomplete="email" required value={email()} onInput={e=>setEmail(e.currentTarget.value)} /></label>
          <fieldset><legend>What brings you to Macro today?</legend><For each={reasons}>{item=><label class="request-demo-choice"><input type="radio" required name="demo-reason" value={item} checked={reason()===item} onChange={()=>setReason(item)}/>{item}</label>}</For></fieldset>
          <fieldset><legend>How many people would start using Macro?</legend><For each={sizes}>{item=><label class="request-demo-choice"><input type="radio" required name="demo-size" value={item} checked={size()===item} onChange={()=>setSize(item)}/>{item}</label>}</For></fieldset>
          <button type="submit" class="site-nav-start request-demo-submit">Request demo</button>
        </form>
      </Match>
      <Match when={step()==='received'}><section class="request-demo-body"><h2 ref={heading} tabindex="-1">Request received</h2><p>The Macro team will review your request.</p></section></Match>
      <Match when={step()==='time'}><section class="request-demo-body">
        <h2 ref={heading} tabindex="-1">Book a demo</h2><p>30 minutes · Macro call</p>
        <fieldset><legend>Select a day</legend><div class="request-demo-slots"><For each={days}>{d=><button type="button" aria-pressed={day()===d} onClick={()=>setDay(d)}>{dayFormat.format(d)}</button>}</For></div></fieldset>
        <fieldset><legend>Available times</legend><div class="request-demo-slots"><For each={[10,13,15]}>{h=>{const at=()=>{const date=new Date(day());date.setHours(h);return date};return <button type="button" onClick={()=>{setSlot(at());advance('attendee')}}>{timeFormat.format(at())}</button>}}</For></div></fieldset>
        <small>Sample times for this preview.</small>
      </section></Match>
      <Match when={step()==='attendee'}><form class="request-demo-body" onSubmit={e=>{e.preventDefault();advance('booked')}}>
        <h2 ref={heading} tabindex="-1">Confirm your time</h2><p>{dayFormat.format(slot()!)} at {timeFormat.format(slot()!)}</p>
        <label class="request-demo-field">Name<input required autocomplete="name"/></label>
        <label class="request-demo-field">Email address<input type="email" value={email()} required/></label>
        <label class="request-demo-field">What tools does your team currently use?<textarea required rows="2"/></label>
        <div class="request-demo-slots"><button type="button" onClick={()=>advance('time')}>Choose another time</button><button class="site-nav-start request-demo-submit" type="submit">Confirm booking</button></div>
      </form></Match>
      <Match when={step()==='booked'}><section class="request-demo-body"><h2 ref={heading} tabindex="-1">Demo booked</h2><Show when={slot()}>{s=><p>{dayFormat.format(s())} at {timeFormat.format(s())}</p>}</Show><small>Preview only. No meeting was scheduled.</small></section></Match>
    </Switch>
  </div>;
}