import { invoke } from '@tauri-apps/api/core';
import { ArrowLeft, House, PanelLeft, RefreshCw, Search, Smartphone } from 'lucide-react';
import { moveSelection } from './launcherKeys';
import { memo, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { KeyboardEvent, PointerEvent, RefObject } from 'react';

interface AndroidApp { id: string; name: string; icon: string }
export interface Catalog { apps: AndroidApp[]; typing: boolean }
type Send = (command: { action: string; [key: string]: string | number }) => void;

const Launcher = memo(function Launcher({ apps, send, screen, hidden, setHidden }: {
  apps: AndroidApp[]; send: Send; screen: RefObject<HTMLDivElement | null>;
  hidden: boolean; setHidden: (hidden: boolean) => void;
}) {
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const sorted = useMemo(() => [...apps].sort((a, b) => a.name.localeCompare(b.name)), [apps]);
  const filtered = sorted.filter(app => app.name.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()));
  const selected = Math.min(index, filtered.length - 1);
  useEffect(() => {
    function find(event: globalThis.KeyboardEvent) {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        setHidden(false);
        requestAnimationFrame(() => { search.current?.focus(); search.current?.select(); });
      }
    }
    window.addEventListener('keydown', find);
    return () => window.removeEventListener('keydown', find);
  }, [setHidden]);
  useEffect(() => {
    list.current?.children[selected]?.scrollIntoView({ block: 'nearest' });
  }, [selected, query]);
  function launch(app: AndroidApp) {
    send({ action: 'launch', id: app.id });
    screen.current?.focus();
  }
  return <aside className="launcher" hidden={hidden} aria-label="App launcher">
    <div className="launcher-title"><h2>Apps <small>{filtered.length}</small></h2>
      <button className="icon-button" title="Refresh apps" aria-label="Refresh apps" onClick={() => send({ action: 'refresh' })}><RefreshCw size={15} /></button>
    </div>
    <label className="search"><Search size={16} />
      <input autoFocus ref={search} placeholder="Search apps  ⌘F" aria-label="Search Android apps" value={query}
        onChange={event => { setQuery(event.target.value); setIndex(0); }}
        onKeyDown={event => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === 'Enter' && filtered[selected]) launch(filtered[selected]);
          if (event.key === 'Escape') { setQuery(''); setIndex(0); screen.current?.focus(); }
          moveSelection(event, list.current, selected, filtered.length, setIndex);
        }} />
    </label>
    <div className="apps" ref={list}>
      {filtered.map((app, i) => <button key={app.id} className={i === selected ? 'chosen' : ''}
        title={app.name} onClick={() => launch(app)}>
        {app.icon ? <img width="36" height="36" alt="" src={'data:image/png;base64,' + app.icon} /> : <Smartphone size={32} />}
        <span>{app.name}</span>
      </button>)}
      {!filtered.length && <p className="notice">{query ? 'No matching apps' : 'No launchable apps found'}</p>}
    </div>
  </aside>;
});

// The image uses object-fit: contain. Never treat black margins as phone pixels.
function point(element: HTMLImageElement, clientX: number, clientY: number) {
  const rect = element.getBoundingClientRect();
  const ratio = element.naturalWidth / element.naturalHeight;
  const width = Math.min(rect.width, rect.height * ratio);
  const height = width / ratio;
  const x = (clientX - rect.left - (rect.width - width) / 2) / width;
  const y = (clientY - rect.top - (rect.height - height) / 2) / height;
  return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y, ratio } : null;
}

export default function Workspace({ frame, catalog, controlId }: { frame: string; catalog: Catalog; controlId: number }) {
  const screen = useRef<HTMLDivElement>(null);
  const image = useRef<HTMLImageElement>(null);
  const start = useRef<{ x: number; y: number; ratio: number; time: number } | null>(null);
  const [problem, setProblem] = useState('');
  const [focused, setFocused] = useState(false);
  const send: Send = useCallback((command: Parameters<Send>[0]) => {
    setProblem('');
    void invoke('phone_input', { controlId, command }).catch(e => setProblem(String(e)));
  }, [controlId]);

  useEffect(() => {
    const img = image.current!;
    let nextWheel = 0;
    function wheel(event: WheelEvent) {
      const pos = point(img, event.clientX, event.clientY);
      if (!pos || !event.deltaY || event.ctrlKey) return;
      event.preventDefault();
      if (performance.now() < nextWheel) return;
      nextWheel = performance.now() + 200;
      const y = Math.max(.32, Math.min(.68, pos.y));
      send({ action: 'gesture', ...pos, y, endX: pos.x, endY: y - Math.sign(event.deltaY) * .26, duration: 175 });
    }
    img.addEventListener('wheel', wheel, { passive: false });
    return () => img.removeEventListener('wheel', wheel);
  }, [send]);

  function down(event: PointerEvent<HTMLImageElement>) {
    if (!event.isPrimary || event.button !== 0) return;
    const pos = point(event.currentTarget, event.clientX, event.clientY);
    if (!pos) return;
    event.preventDefault();
    screen.current?.focus();
    event.currentTarget.setPointerCapture(event.pointerId);
    start.current = { ...pos, time: performance.now() };
  }
  function up(event: PointerEvent<HTMLImageElement>) {
    const from = start.current;
    start.current = null;
    const to = point(event.currentTarget, event.clientX, event.clientY);
    if (!from || !to || from.ratio !== to.ratio) return;
    const { x, y, ratio, time } = from;
    send({ action: 'gesture', x, y, ratio, endX: to.x, endY: to.y, duration: Math.min(1000, Math.round(performance.now() - time)) });
  }
  function key(event: KeyboardEvent<HTMLDivElement>) {
    if (event.nativeEvent.isComposing || event.metaKey || event.altKey) return;
    if (event.ctrlKey && event.key.toLowerCase() === 'h') send({ action: 'home' });
    else if (event.ctrlKey) return;
    else if (event.key === 'Escape') send({ action: 'back' });
    else if (!catalog.typing) return;
    else if (event.key === 'Enter') send({ action: 'enter' });
    else if (event.key === 'Backspace') send({ action: 'backspace' });
    else if ([...event.key].length === 1) send({ action: 'text', text: event.key });
    else return;
    event.preventDefault();
  }
  return <div className={`workspace${focused ? ' concentrate' : ''}`}>
    <Launcher apps={catalog.apps} send={send} screen={screen} hidden={focused} setHidden={setFocused} />
    <div className="viewer">
      <div className="screen interactive" ref={screen} tabIndex={0} onKeyDown={key} aria-label="Control Android screen">
        <img ref={image} draggable={false} onPointerDown={down} onPointerUp={up} onPointerCancel={() => { start.current = null; }}
          src={frame} alt="Live Android screen" />
      </div>
      <div className="navigation">
        <button className="icon-button" aria-label="Focus mode" title={focused ? 'Show launcher' : 'Hide launcher'} aria-pressed={focused}
          onClick={() => { setFocused(!focused); screen.current?.focus(); }}><PanelLeft size={18} /></button>
        <button className="button" onClick={() => send({ action: 'back' })}><ArrowLeft size={15} />Back · Esc</button>
        <button className="button" onClick={() => send({ action: 'home' })}><House size={15} />Home · ⌃H</button>
      </div>
      <p role="status">{problem || (catalog.typing ? 'Click a text field to type. Drag or scroll to swipe.' : 'Tap and swipe enabled. Typing requires Android 13+.')}</p>
    </div>
  </div>;
}
