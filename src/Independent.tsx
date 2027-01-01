import { invoke } from '@tauri-apps/api/core';
import { ArrowUpRight, MonitorSmartphone, RefreshCw, Search, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

interface Phone { serial: string; transport: string; model: string }
interface Windows { open: string[]; error: string | null }
type Apps = Record<string, string>;

export default function Independent({ onExit }: { onExit: () => void }) {
  const [installed, setInstalled] = useState(false);
  const [busy, setBusy] = useState('Checking tools…');
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const [phones, setPhones] = useState<Phone[]>([]);
  const [phone, setPhone] = useState<Phone | null>(null);
  const [pairing, setPairing] = useState(true);
  const [address, setAddress] = useState('');
  const [code, setCode] = useState('');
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
    setNotice('');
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

  function changeStep(pair: boolean) {
    setAddress(''); setCode(''); setPairing(pair); setError(''); setNotice('');
  }
  async function connect() {
    const pairingCode = pairing ? code : null;
    setCode('');
    await invoke('independent_connect', { address, code: pairingCode });
    if (pairing) {
      changeStep(false);
      setNotice('Paired. Select your phone below, or connect with the port on the main Wireless debugging page.');
    } else {
      setAddress('');
      setNotice('Connected. Select your device below to load its apps.');
    }
    await refresh();
  }
  async function load(device: Phone) {
    const result = await invoke<Apps>('independent_apps', { serial: device.serial, transport: device.transport });
    setApps(result); setPhone(device); setQuery(''); setIndex(0); setCode(''); setAddress('');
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
    <p className="explain">Run Android apps in separate Mac windows. Apps still run on your phone and share its data. Some apps may reopen on the phone or block a second display.</p>
    {busy && <p className="notice" role="status">{busy}</p>}
    {error && <p className="notice" role="alert">{error}</p>}
    {notice && <p className="notice" role="status">{notice}</p>}
    {!installed ? <div className="device-panel empty">
      <span className="empty-icon"><MonitorSmartphone size={32} /></span>
      <h2>Set up Independent Mode</h2>
      <p>Install scrcpy 5.2 and Android Debug Bridge (ADB) from Genymobile’s GitHub release for Apple Silicon. PocketPane checks the download before installing it in Application Support.</p>
      <button className="button primary" disabled={!!busy} onClick={() => run('Downloading and verifying tools…', () => setup(true))}>Install tools · 13 MB</button>
    </div> : !phone ? <>
      <div className="device-panel setup-panel">
        <div className="launcher-title"><h2>Authorized devices</h2>
          <button className="button" disabled={!!busy} onClick={() => run('Checking devices…', refresh)}><RefreshCw size={14} />Refresh</button>
        </div>
        {phones.length === 0 && <p>No authorized devices. Pair below or connect by USB with USB debugging enabled and approve this Mac on the phone.</p>}
        {phones.map(device => <div className="device" key={device.transport}>
          <div className="identity"><strong>{device.model}</strong><p>{device.serial}</p></div>
          <button className="button primary" disabled={!!busy} onClick={() => run('Loading launchable apps…', () => load(device))}>Load apps</button>
        </div>)}
      </div>
      <div className="device-panel setup-panel">
        <h2>Wireless debugging · Galaxy A14 5G</h2>
        <p>On the same private Wi-Fi, open Settings → Developer options → Wireless debugging. This pairing is separate from PocketPane’s QR code.</p>
        <details><summary>Can’t find Developer options?</summary><p>Settings → About phone → Software information → tap Build number seven times. Confirm on your own phone and return to Settings.</p></details>
        <div className="step-buttons">
          <button disabled={!!busy} className={'button' + (pairing ? ' primary' : '')} onClick={() => changeStep(true)}>1. Pair this Mac</button>
          <button disabled={!!busy} className={'button' + (!pairing ? ' primary' : '')} onClick={() => changeStep(false)}>2. Connect</button>
        </div>
        <p>{pairing ? 'Tap “Pair device with pairing code”. Enter the temporary address and code from that dialog.' : 'Use “IP address & port” on the main Wireless debugging page. This is different from the pairing port.'}</p>
        <form onSubmit={e => { e.preventDefault(); if (!busy) void run(pairing ? 'Pairing…' : 'Connecting…', connect); }}>
          <input required autoComplete="off" spellCheck={false} aria-label="Phone IP address and port" placeholder="192.168.1.10:37801" value={address} onChange={e => setAddress(e.target.value)} />
          {pairing && <input required type="password" inputMode="numeric" autoComplete="off" maxLength={6} pattern="[0-9]{6}" aria-label="Wireless debugging pairing code" placeholder="6-digit code" value={code} onChange={e => setCode(e.target.value)} />}
          <button disabled={!!busy} className="button primary">{pairing ? 'Pair' : 'Connect'}</button>
        </form>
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
    <p className="explain"><strong>Only authorize a Mac you trust.</strong> Debugging grants broad device access, independent of screen sharing. Closing a window can end its Android task. To revoke access, turn off debugging and forget this Mac on the phone.</p>
  </section>;
}
