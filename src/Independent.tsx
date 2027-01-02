import { invoke } from '@tauri-apps/api/core';
import { Cable, ExternalLink, LayoutGrid, MonitorSmartphone, PanelLeft, RefreshCw, Search, ShieldCheck, Smartphone, Volume2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';

import { moveSelection } from './launcherKeys';
import EmbeddedViewer, { createViewer, supportsViewer, type Viewer } from './EmbeddedViewer';

interface Phone { serial: string; transport: string; model: string; status: 'device' | 'unauthorized' | 'offline' }
interface Windows { open: string[]; error: string | null }
type Apps = Record<string, string>;

export default function Independent({ onExit, usbSession, setUsbSession }: {
  onExit: () => void; usbSession: boolean; setUsbSession: (active: boolean) => void;
}) {
  const [installed, setInstalled] = useState(false);
  const [busy, setBusy] = useState('Checking tools…');
  const [error, setError] = useState('');
  const [phones, setPhones] = useState<Phone[]>([]);
  const [phone, setPhone] = useState<Phone | null>(null);
  const [apps, setApps] = useState<Apps>({});
  const [icons, setIcons] = useState<Record<string, string> | null>(null);
  const [audio, setAudio] = useState(true);
  const [open, setOpen] = useState<string[]>([]);
  const [tabs, setTabs] = useState<string[]>([]);
  const [active, setActive] = useState('');
  const [tabStatus, setTabStatus] = useState<Record<string, string>>({});
  const [external, setExternal] = useState(false);
  const [focusMode, setFocusMode] = useState(false);
  const focused = focusMode && tabs.length > 0;
  const viewers = useRef(new Map<string, Viewer>());
  const embedAvailable = supportsViewer();
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const results = useMemo(() => {
    const term = query.trim().toLocaleLowerCase();
    return Object.entries(apps).filter(([id, label]) => `${label} ${id}`.toLocaleLowerCase().includes(term))
      .sort((a, b) => a[1].localeCompare(b[1]));
  }, [apps, query]);
  const standaloneOpen = open.some(id => !tabs.includes(id));

  async function run(label: string, fn: () => Promise<void>) {
    setBusy(label);
    setError('');
    try { await fn(); }
    catch (err) { setError(String(err)); }
    finally { setBusy(''); }
  }
  async function refresh() {
    setPhones(await invoke<Phone[]>('independent_devices'));
  }
  async function setup(install: boolean) {
    const available = await invoke<boolean>('independent_setup', { install });
    setInstalled(available);
  }
  async function begin() {
    setUsbSession(true);
    try { await invoke('independent_begin'); }
    catch (err) { setUsbSession(false); throw err; }
    try { await refresh(); }
    catch (err) { await close(null); throw err; }
  }
  useEffect(() => {
    void run('Checking tools…', () => setup(false));
    const live = viewers.current;
    return () => { live.forEach(v => v.dispose()); live.clear(); };
  }, []);
  useEffect(() => {
    if (!tabs.includes(active)) setActive(tabs.at(-1) || '');
  }, [tabs, active]);
  useEffect(() => {
    if (!phone) return;
    function find(event: KeyboardEvent) {
      if (!event.metaKey || event.altKey || event.ctrlKey) return;
      if (event.key.toLowerCase() === 'f') {
        event.preventDefault();
        setFocusMode(false);
        requestAnimationFrame(() => { search.current?.focus(); search.current?.select(); });
      } else if (/^[123]$/.test(event.key) && tabs[Number(event.key) - 1]) {
        event.preventDefault(); setActive(tabs[Number(event.key) - 1]);
      }
    }
    window.addEventListener('keydown', find);
    return () => window.removeEventListener('keydown', find);
  }, [phone, tabs]);
  useEffect(() => { if (!tabs.length) setFocusMode(false); }, [tabs.length]);
  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [query, index, apps]);
  useEffect(() => {
    setIcons(null);
    if (!phone) return;
    let stopped = false;
    // Keep search and launch available even when a phone cannot render icons.
    void invoke<Record<string, string>>('independent_icons', { transport: phone.transport })
      .then(result => { if (!stopped) setIcons(result || {}); })
      .catch(() => { if (!stopped) setIcons({}); });
    return () => { stopped = true; };
  }, [phone, apps]);
  useEffect(() => {
    if (!phone || busy || !standaloneOpen) return;
    let stopped = false;
    const timer = window.setInterval(async () => {
      try {
        const status = await invoke<Windows>('independent_windows');
        if (stopped) return;
        setOpen(previous => previous.length === status.open.length && previous.every(id => status.open.includes(id)) ? previous : status.open);
        if (status.error) setError(status.error);
      } catch (err) { if (!stopped) setError(String(err)); }
    }, 1000);
    return () => { stopped = true; window.clearInterval(timer); };
  }, [phone, busy, standaloneOpen]);

  useEffect(() => {
    if (!usbSession || busy) return;
    let stopped = false;
    let timer: number;
    async function scan() {
      try {
        const devices = await invoke<Phone[]>('independent_devices');
        if (stopped) return;
        if (!phone) setPhones(devices);
        if (phone && !devices.some(d => d.status === 'device' && d.transport === phone.transport && d.serial === phone.serial)) {
          clearTabs();
          setUsbSession(false); setPhone(null); setPhones([]); setOpen([]); setApps({});
          setError('USB disconnected. Start another session to reconnect.');
        }
      } catch (err) {
        if (!stopped) {
          setError(String(err));
          await close(null).catch(() => setError('Could not end USB access. Disconnect the cable and quit PocketPane.'));
        }
      }
      if (!stopped) timer = window.setTimeout(scan, 2500);
    }
    timer = window.setTimeout(scan, 2500);
    return () => { stopped = true; window.clearTimeout(timer); };
  }, [usbSession, busy, phone]);
  async function load(device: Phone) {
    const result = await invoke<Apps>('independent_apps', { serial: device.serial, transport: device.transport });
    setApps(result); setPhone(device); setQuery(''); setIndex(0);
  }
  function showTab(id: string) {
    setActive(id);
    if (matchMedia('(max-width: 620px)').matches) setFocusMode(true);
  }
  function launch(id: string) {
    if (!phone || busy) return;
    if (tabs.includes(id)) { showTab(id); return; }
    if (open.includes(id)) return;
    void run(`Opening ${apps[id]}…`, async () => {
      if (external || !embedAvailable) {
        await invoke('independent_launch', { id, transport: phone.transport, audio });
      } else {
        let stopped = false;
        const viewer = createViewer(audio, message => {
          setTabStatus(previous => ({ ...previous, [id]: message }));
        }, message => {
          stopped = true;
          void close(id).catch(() => {});
          setError(message || `Couldn’t keep ${apps[id]} open here. Try “Open in separate windows”.`);
        }, () => { void invoke('independent_tab_resync', { id }).catch(() => {}); });
        viewers.current.set(id, viewer);
        setTabStatus(previous => ({ ...previous, [id]: 'Connecting to Android display…' }));
        try {
          await invoke('independent_embed', { id, transport: phone.transport, audio, stream: viewer.stream, audioStream: viewer.audioStream });
        } catch (err) { viewer.dispose(); viewers.current.delete(id); throw err; }
        if (stopped) return;
        setTabs(previous => [...previous, id]); showTab(id);
      }
      setOpen(previous => [...previous, id]);
    });
  }
  async function close(id: string | null) {
    await invoke('independent_close', { id });
    if (id) {
      viewers.current.get(id)?.dispose(); viewers.current.delete(id);
      setTabs(previous => previous.filter(item => item !== id));
      setOpen(previous => previous.filter(item => item !== id));
    } else {
      clearTabs(); setUsbSession(false); setPhones([]); setOpen([]); setApps({}); setPhone(null);
    }
  }
  function clearTabs() {
    viewers.current.forEach(viewer => viewer.dispose()); viewers.current.clear();
    setTabs([]); setActive(''); setTabStatus({});
  }

  return <section className={`independent ${usbSession ? 'usb-live' : ''} ${phone ? 'studio' : ''}`}>
    {usbSession && <header className="session-bar">
      <span className="brand-icon" /><div className="identity"><strong>{phone?.model || 'USB devices'}</strong>
        <p>{phone ? <><span className="online">USB</span> · {open.length} of 3 apps open</> : 'Independent apps'}</p></div>
      {phone && <>
        <button className="icon-button" aria-label="Focus mode" title={focused ? 'Show launcher' : 'Hide launcher'} aria-pressed={focused} disabled={!tabs.length} onClick={() => setFocusMode(!focused)}><PanelLeft size={18} /></button>
        <button className="button secondary-action" disabled={!!busy || !!open.length} onClick={() => run('Ending USB session…', () => close(null))}>Switch phone</button>
      </>}
      <button className="button" disabled={!!busy} onClick={() => run('Closing…', async () => { await close(null); onExit(); })}>
        <X size={15} />{open.length ? 'Close all & exit' : 'Exit mode'}
      </button>
    </header>}
    {!phone && <header className="page-heading"><div><h1>{usbSession ? 'Connect your phone' : 'Independent apps'}</h1>
      <p>Use USB for app windows and keep your hotspot for internet.</p></div>
    </header>}
    {busy && <p className="notice" role="status">{busy}</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {!installed && busy ? null : !installed ? <div className="device-panel empty">
      <span className="empty-icon"><MonitorSmartphone size={32} /></span>
      <h2>Set up Independent Mode</h2>
      <p>Install scrcpy 5.2 and Android Debug Bridge (ADB) from Genymobile’s GitHub release for Apple Silicon. PocketPane checks the download before installing it in Application Support.</p>
      <button className="button primary" disabled={!!busy} onClick={() => run('Downloading and verifying tools…', () => setup(true))}>Install tools · 13 MB</button>
    </div> : !usbSession ? <div className="device-panel setup-panel">
      <h2><ShieldCheck />Allow USB access for this session?</h2>
      <p>Android debugging gives this Mac broad phone access, including outside PocketPane. Only use your own trusted Mac. Leave “Always allow” unchecked on your phone.</p>
      <p>PocketPane will check for USB devices. Choosing Load apps reads app names and icons using temporary tools on your phone. Opening an app allows mouse and keyboard control.</p>
      <p>Closing PocketPane does not revoke Android debugging. Disconnect the cable and turn off USB debugging when finished.</p>
      <div className="step-buttons">
        <button className="button" disabled={!!busy} onClick={onExit}>Cancel</button>
        <button className="button primary" disabled={!!busy} onClick={() => run('Checking USB devices…', begin)}>Start USB session</button>
      </div>
    </div> : !phone ? <>
      <div className="device-panel setup-panel">
        <div className="launcher-title"><Cable size={20} /><h2>USB devices</h2>
          <button className="button" disabled={!!busy} onClick={() => run('Checking devices…', refresh)}><RefreshCw size={14} />Refresh</button>
        </div>
        {phones.length === 0 && !busy && <p role="status">Waiting for a USB device. Unlock your phone and use a cable that supports data, not just charging.</p>}
        {phones.map(device => <div className="device" key={device.transport}>
          <span className="tile"><Smartphone size={22} /></span>
          <div className="identity"><strong>{device.model}</strong><p className={device.status === 'device' ? 'online' : ''}>{device.status === 'device' && 'Connected · '}{device.serial}</p></div>
          {device.status === 'device'
            ? <button className="button primary" disabled={!!busy} onClick={() => run('Loading launchable apps…', () => load(device))}>Load apps</button>
            : <p role="status">{device.status === 'unauthorized' ? 'Unlock your phone and review the USB debugging prompt.' : 'Offline — reconnect the USB cable.'}</p>}
        </div>)}
      </div>
      <div className="device-panel setup-panel">
        <h2>USB setup</h2>
        <ol className="steps">
          <li>Enable USB debugging in Settings → Developer options.
            <details><summary>Find Developer options on Samsung</summary><p>Open Settings → About phone → Software information. Tap Build number seven times, confirm, then return to Settings.</p></details>
          </li>
          <li>Connect a USB data cable and approve your Mac on the unlocked phone.</li>
          <li>Choose Load apps beside your phone, then search for an app.</li>
        </ol>
      </div>
    </> : <div className="studio-body">
      {standaloneOpen && <div className="step-buttons">{open.filter(id => !tabs.includes(id)).map(id => <button key={id} className="button" disabled={!!busy} onClick={() => run('Closing…', () => close(id))}><X size={15} />Close {apps[id]}</button>)}</div>}
      <div className={`viewer-layout${focused ? ' concentrate' : ''}`}><aside hidden={focused} className="viewer-launcher" aria-label="App launcher">
      <div className="launcher-title"><h2>Apps <small>{results.length}</small></h2>
        <button className="icon-button" title="Refresh apps" aria-label="Refresh apps" disabled={!!busy || !!open.length} onClick={() => run('Refreshing…', () => load(phone))}><RefreshCw size={16} /></button>
      </div>
      <label className="search"><Search size={16} /><input autoFocus ref={search} aria-label="Search independent apps" placeholder="Search apps  ⌘F" value={query}
        onChange={e => { setQuery(e.target.value); setIndex(0); }} onKeyDown={e => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === 'Enter' && results[index]) launch(results[index][0]);
          if (e.key === 'Escape') { setQuery(''); setIndex(0); }
          moveSelection(e, list.current, index, results.length, setIndex);
        }} /></label>
      <div className="independent-list" ref={list}>{results.map(([id, label], i) =>
        <button key={id} title={label} disabled={!!busy || (open.includes(id) && !tabs.includes(id))} aria-current={id === active || undefined} className={index === i ? 'chosen' : ''} onClick={() => launch(id)}>
          {icons?.[id] ? <img src={`data:image/png;base64,${icons[id]}`} alt="" width={44} height={44} />
            : <span className="tile" aria-hidden="true"><LayoutGrid size={24} /></span>}
          <span className="app-label">{label}</span>
        </button>)}</div>
      {icons && !Object.keys(icons).length && <p role="status">Phone icons unavailable. You can still open apps or try Refresh apps.</p>}
      {!results.length && <p>No matching apps.</p>}
      <div className="options">
        <label className="toggle"><Volume2 size={16} />Play phone audio on this Mac<input type="checkbox" checked={audio} disabled={!!open.length} onChange={e => setAudio(e.target.checked)} /></label>
        <small>Android 13+ · Some apps block capture. Close all apps to change.</small>
        {embedAvailable ? <label className="toggle"><ExternalLink size={16} />Open in separate windows<input type="checkbox" checked={external} onChange={e => setExternal(e.target.checked)} /></label>
          : <p>Embedded video unavailable. Apps open in separate windows.</p>}
      </div>
      </aside><section className="viewer-pane" aria-label="Open Android apps">
        {tabs.length ? <div className="viewer-tabs" aria-label="Switch Android apps">{tabs.map((id, i) => <div key={id} className={id === active ? 'active' : ''}>
          <button className="button" title={`${apps[id]} · ⌘${i + 1}`} aria-pressed={id === active} onClick={() => setActive(id)}>{icons?.[id] && <img src={`data:image/png;base64,${icons[id]}`} alt="" width={18} height={18} />}<span>{apps[id]}</span></button>
          <button className="button" disabled={!!busy} aria-label={`Close ${apps[id]}`} onClick={() => run('Closing…', () => close(id))}><X size={14} /></button>
        </div>)}</div> : <div className="viewer-placeholder"><span className="empty-icon"><MonitorSmartphone size={30} /></span><h2>{external || !embedAvailable ? 'Separate windows' : 'Open your first tab'}</h2><p>{external || !embedAvailable ? 'Choose an app to launch it outside PocketPane.' : 'Choose an app in the launcher or press ⌘F to search.'}</p></div>}
        {tabs.map(id => {
          const viewer = viewers.current.get(id);
          return viewer && <div key={id} className="viewer-tab-panel" hidden={id !== active}>
            {tabStatus[id] && <p role="status">{tabStatus[id]}</p>}
            <EmbeddedViewer id={id} label={apps[id]} viewer={viewer} active={id === active} />
          </div>;
        })}
      </section></div>
    </div>}
    {phone ? <footer className="studio-footer"><span>⌘F Search · ⌘1–3 Switch tabs · Esc Back</span><span>Turn off USB debugging when finished.</span></footer>
      : <p className="explain">Apps run on your phone. Some may reopen there or block a second display. Closing a window can end its Android task.</p>}
  </section>;
}
