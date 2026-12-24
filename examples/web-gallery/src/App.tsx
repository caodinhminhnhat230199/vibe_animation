import { useEffect, useRef, useState } from 'react';
import { VbiePlayer, type VbieEvent, type VbieHandle } from '@vbie/react';
import { EventLog } from './EventLog';
import { FpsMeter } from './FpsMeter';
import { FIXTURES } from './fixtures';
import { applyRecap, SAMPLE, share, shareCard } from './recap';
import { RecapForm } from './RecapForm';

const COUNTS = [1, 10, 50] as const;

const isStory = (fixture: string) => fixture.startsWith('year-recap');

/** `Button` for the button fixtures, `Story` for the year recap; empty plays the first animation. */
const stateMachineFor = (fixture: string) =>
  fixture.startsWith('button') ? 'Button' : isStory(fixture) ? 'Story' : '';

const pad = (v: number, n = 2) => String(v).padStart(n, '0');
const logLine = (e: VbieEvent, at: Date) =>
  [
    `${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}.${pad(at.getMilliseconds(), 3)}`,
    e.name,
    ...(e.payload ? [e.payload] : []),
  ].join(' ');

export function App() {
  const params = new URLSearchParams(location.search);
  const requested = Number(params.get('benchmark'));
  const benchmark = requested === 10 || requested === 50 ? requested : null;
  const fixture = params.get('fixture');
  const [count, setCount] = useState<number>(benchmark ?? 1);
  const [name, setName] = useState(() => FIXTURES.find((file) => file.name === fixture)?.name ?? 'bounce.vbie.json');
  // The field is a draft; Enter or blur applies it, so typing does not recreate the players per key.
  const [draft, setDraft] = useState(stateMachineFor(name));
  const [machine, setMachine] = useState(draft);
  const [log, setLog] = useState<string[]>([]);
  const handles = useRef<(VbieHandle | null)[]>([]); // one per player; null once unmounted
  const url = FIXTURES.find((f) => f.name === name)?.url ?? '';
  const [recap, setRecap] = useState(SAMPLE);
  useEffect(() => {
    // The view model queues these until the player has loaded.
    if (isStory(name)) for (const handle of handles.current) if (handle?.viewModel()) applyRecap(handle.viewModel()!, recap);
  }, [name, machine, count, recap]);
  const pick = (fixture: string) => {
    setName(fixture);
    setDraft(stateMachineFor(fixture));
    setMachine(stateMachineFor(fixture));
  };
  const apply = () => {
    setDraft(draft.trim());
    setMachine(draft.trim());
  };
  const onEvent = (e: VbieEvent) => {
    setLog((l) => [logLine(e, new Date()), ...l].slice(0, 20));
    if (isStory(name) && e.name === 'share') shareCard(url, recap).then(share).catch(console.error);
  };
  const players = Array.from({ length: count }, (_, i) => (
    <VbiePlayer
      key={`${name}-${machine}-${i}`}
      ref={(handle) => { handles.current[i] = handle; }}
      src={url}
      stateMachine={machine || undefined}
      onEvent={benchmark ? undefined : onEvent}
      style={{ width: '100%', height: benchmark ? '100%' : undefined, minWidth: 0, minHeight: 0, aspectRatio: benchmark ? undefined : isStory(name) ? '9 / 16' : '1', background: '#f1f3f5' }}
    />
  ));
  if (benchmark) {
    const columns = benchmark === 50 ? 10 : 5;
    return (
      <main style={{ display: 'grid', height: '100dvh', gridTemplateRows: 'auto minmax(0, 1fr)' }}>
        <header>{count} players · {name}<FpsMeter benchmark /></header>
        <div style={{ display: 'grid', gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`, gridTemplateRows: `repeat(${count / columns}, minmax(0, 1fr))`, gap: 2 }}>
          {players}
        </div>
      </main>
    );
  }
  return (
    <div style={{ fontFamily: 'system-ui, sans-serif', padding: 16 }}>
      <FpsMeter />
      <p>
        Players:{' '}
        {COUNTS.map((n) => (
          <button key={n} onClick={() => setCount(n)} disabled={n === count} style={{ marginRight: 8 }}>
            {n}
          </button>
        ))}
        <select value={name} onChange={(e) => pick(e.target.value)}>
          {FIXTURES.map((f) => (
            <option key={f.name} value={f.name}>
              {f.name}
            </option>
          ))}
        </select>{' '}
        <label>
          State machine{' '}
          <input
            value={draft}
            placeholder="first animation"
            onChange={(e) => setDraft(e.target.value)}
            onBlur={apply}
            onKeyDown={(e) => e.key === 'Enter' && apply()}
          />
        </label>{' '}
        {machine && (
          <button onClick={() => handles.current.forEach((h) => h?.fireTrigger('success'))}>Fire success</button>
        )}
      </p>
      {isStory(name) && <RecapForm value={recap} onChange={setRecap} />}
      <div style={{ display: 'grid', gridTemplateColumns: `repeat(auto-fill, minmax(${isStory(name) ? 'min(360px, 100%), 360px' : '120px, 1fr'}))`, gap: 8 }}>
        {players}
      </div>
      <EventLog lines={log} />
    </div>
  );
}
