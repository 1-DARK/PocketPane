import { invoke } from '@tauri-apps/api/core';
import { ArrowUpRight, MonitorSmartphone, RefreshCw, Search, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

interface Phone { serial: string; transport: string; model: string; status: 'device' | 'unauthorized' | 'offline' }
interface Windows { open: string[]; error: string | null }
type Apps = Record<string, string>;

export default function Independent({ onExit }: { onExit: () => void }) {
  const [installed, setInstalled] = useState(false);
  const [busy, setBusy] = useState('Checking tools…');
  const [error, setError] = useState('');
  const [phones, setPhones] = useState<Phone[]>([]);
  const [phone, setPhone] = useState<Phone | null>(null);
  const [apps, setApps] = useState<Apps>({});
  const [open, setOpen] = useState<string[]>([]);
  const [query, setQuery] = useState('');
  const [index, setIndex] = useState(0);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const results = Object.entries(apps).filter(([id, label]) =>
    `${label} ${id}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())
  ).sort((a,b) => a[1].localeCompare(b[1]));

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
    if (available) await refresh();
  }
  useEffect(() => { void run('Checking tools…', () => setup(false)); }, []);
  useEffect(() => {
    if (!phone) return;
    function find(event: KeyboardEvent) {
      if (event.metaKey && event.key.toLowerCase() === 'f') {
        event.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    }
    window.addEventListener('keydown', find);
    return () => window.removeEventListener('keydown', find);
  }, [phone]);
  useEffect(() => {
    list.current?.children[index]?.scrollIntoView({ block: 'nearest' });
  }, [query, index]);
  useEffect(() => {
    if (!phone || busy || !open.length) return;
    let stopped = false;
    const timer = window.setInterval(async () => {
      try {
        const status = await invoke<Windows>('independent_windows');
        if (stopped) return;
        setOpen(status.open);
        if (status.error) setError(status.error);
      } catch (err) { if (!stopped) setError(String(err)); }
    }, 1000);
    return () => { stopped = true; window.clearInterval(timer); };
  }, [phone, busy, open.length]);

  useEffect(() => {
    if (!installed || busy) return;
    let stopped = false;
    let timer: number;
    async function scan() {
      try {
        const devices = await invoke<Phone[]>('independent_devices');
        if (stopped) return;
        setPhones(devices);
        if (phone && !devices.some(d => d.status === 'device' && d.transport === phone.transport && d.serial === phone.serial)) {
          setPhone(null); setOpen([]); setApps({});
          setError('USB connection ended. Reconnect your phone and choose Load apps again.');
        }
      } catch (err) { if (!stopped) setError(String(err)); }
      if (!stopped) timer = window.setTimeout(scan, 2500);
    }
    timer = window.setTimeout(scan, 2500);
    return () => { stopped = true; window.clearTimeout(timer); };
  }, [installed, busy, phone]);
  async function load(device: Phone) {
    const result = await invoke<Apps>('independent_apps', { serial: device.serial, transport: device.transport });
    setApps(result); setPhone(device); setQuery(''); setIndex(0);
  }
  function launch(id: string) {
    if (!phone || busy || open.includes(id)) return;
    void run(`Opening ${apps[id]}…`, async () => {
      await invoke('independent_launch', { id, transport: phone.transport });
      setOpen(previous => [...previous, id]);
    });
  }
  async function close(id: string | null) {
    await invoke('independent_close', { id });
    if (id) setOpen(previous => previous.filter(item => item !== id));
    else { setOpen([]); setApps({}); setPhone(null); }
  }

  return <section className="independent">
    <div className="topbar">
      <h1>Independent apps</h1>
      <button className="button" disabled={!!busy} onClick={() => run('Closing…', async () => { await close(null); onExit(); })}>
        <X size={15} />{open.length ? 'Close all & exit' : 'Exit mode'}
      </button>
    </div>
    <p className="explain"><strong>USB for apps · Hotspot for internet</strong><br />Keep your Mac on your phone’s hotspot. App windows use a USB data cable, not Wi-Fi. No PocketPane APK or wireless debugging required.</p>
    {busy && <p className="notice" role="status">{busy}</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {!installed ? <div className="device-panel empty">
      <span className="empty-icon"><MonitorSmartphone size={32} /></span>
      <h2>Set up Independent Mode</h2>
      <p>Install scrcpy 5.2 and Android Debug Bridge (ADB) from Genymobile’s GitHub release for Apple Silicon. PocketPane checks the download before installing it in Application Support.</p>
      <button className="button primary" disabled={!!busy} onClick={() => run('Downloading and verifying tools…', () => setup(true))}>Install tools · 13 MB</button>
    </div> : !phone ? <>
      <div className="device-panel setup-panel">
        <div className="launcher-title"><h2>USB devices</h2>
          <button className="button" disabled={!!busy} onClick={() => run('Checking devices…', refresh)}><RefreshCw size={14} />Refresh</button>
        </div>
        {phones.length === 0 && !busy && <p role="status">Waiting for a USB device. Unlock your phone and use a cable that supports data, not just charging.</p>}
        {phones.map(device => <div className="device" key={device.transport}>
          <div className="identity"><strong>{device.model}</strong><p>{device.serial}</p></div>
          {device.status === 'device'
            ? <button className="button primary" disabled={!!busy} onClick={() => run('Loading launchable apps…', () => load(device))}>Load apps</button>
            : <p role="status">{device.status === 'unauthorized' ? 'Unlock your phone and review the USB debugging prompt.' : 'Offline — reconnect the USB cable.'}</p>}
        </div>)}
      </div>
      <div className="device-panel setup-panel">
        <h2>Connect your Galaxy A14 5G</h2>
        <p>1. For internet, turn on Mobile data and Mobile Hotspot on your Samsung. Join that hotspot from Wi-Fi on your Mac.</p>
        <p>2. On your phone, open Settings → Developer options → USB debugging. Leave USB tethering off.</p>
        <details><summary>Can’t find Developer options?</summary><p>Settings → About phone → Software information → tap Build number seven times. Confirm on your own phone and return to Settings.</p></details>
        <p>3. Connect the USB cable and approve only your own Mac on the phone. Select Load apps above. Keep the cable connected while using apps.</p>
      </div>
    </> : <div className="device-panel setup-panel">
      <div className="launcher-title"><h2>{phone.model} · {results.length} apps</h2>
        <button className="button" disabled={!!busy || !!open.length} onClick={() => run('Refreshing…', () => load(phone))}>Refresh apps</button>
        <button className="button" disabled={!!busy || !!open.length} onClick={() => run('Checking devices…', async () => { await close(null); await refresh(); })}>Switch phone</button>
      </div>
      {open.length > 0 && <div className="step-buttons">{open.map(id => <button key={id} className="button" disabled={!!busy} onClick={() => run('Closing…', () => close(id))}><X size={15} />Close {apps[id]}</button>)}</div>}
      <label className="search"><Search size={16} /><input autoFocus ref={search} aria-label="Search independent apps" placeholder="Search apps — try WhatsApp  ⌘F" value={query}
        onChange={e => { setQuery(e.target.value); setIndex(0); }} onKeyDown={e => {
          if (e.nativeEvent.isComposing) return;
          if (e.key === 'Enter' && results[index]) launch(results[index][0]);
          if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault(); setIndex(Math.max(0, Math.min(results.length - 1, index + (e.key === 'ArrowDown' ? 1 : -1))));
          }
        }} /></label>
      <div className="independent-list" ref={list}>{results.map(([id, label], i) =>
        <button key={id} disabled={!!busy || open.includes(id)} className={'button' + (index === i ? ' chosen' : '')} onClick={() => launch(id)}>
          <span>{label}<small>{id}</small></span>{open.includes(id) ? 'Open' : <ArrowUpRight size={17} />}
        </button>)}</div>
      {!results.length && <p>No matching apps.</p>}
    </div>}
    <p className="explain">Apps run on your phone. Some may reopen there or block a second display. Closing a window can end its Android task.</p>
    <p className="explain"><strong>Only authorize a Mac you trust.</strong> USB debugging grants broad access. Turn it off when finished. To clear all trusted computers, use Revoke USB debugging authorizations in Developer options.</p>
  </section>;
}
