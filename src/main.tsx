import { invoke, isTauri } from '@tauri-apps/api/core';
import { MonitorSmartphone, QrCode, Smartphone, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import Workspace, { type Catalog } from './Workspace';
import Updates from './Updates';
import Independent from './Independent';
import './styles.css';

interface Device { id: string; name: string; online: boolean }
interface Status {
  devices: Device[];
  pairing: { qr: string | null; otp: string | null; seconds: number } | null;
  active: string | null;
  message: string | null;
  discoveryWarning: boolean;
  frameId: number;
  revision: number;
  controlId: number | null;
  catalog: Catalog | null;
  frame: string | null;
}

function App() {
  const [status, setStatus] = useState<Status>();
  const [independent, setIndependent] = useState(false);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [frame, setFrame] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [forget, setForget] = useState('');
  const [attempt, retry] = useState(0);
  const pairing = status?.pairing;
  const active = status?.devices.find(d => d.id === status.active);

  useEffect(() => {
    let stopped = false;
    let timer: number | undefined;
    let lastFrame = 0;
    let lastRevision = 0;
    async function refresh() {
      try {
        const next = await invoke<Status>('session_status', { lastFrame, lastRevision });
        if (stopped) return;
        if (next.controlId === null) setCatalog(null);
        else if (next.catalog) setCatalog(next.catalog);
        lastRevision = next.revision;
        if (!next.active) setFrame(null);
        else if (next.frame) setFrame('data:image/jpeg;base64,' + next.frame);
        lastFrame = next.frameId;
        setStatus(next);
        timer = window.setTimeout(refresh, next.active ? 125 : 400);
      } catch (e) { if (!stopped) setError(String(e)); }
    }
    setError('');
    if (!isTauri()) setError('Open the PocketPane desktop app to pair your phone.');
    else invoke('listen').then(refresh).catch(e => { if (!stopped) setError(String(e)); });
    return () => { stopped = true; window.clearTimeout(timer); };
  }, [attempt]);

  async function command(action: string, id?: string) {
    setBusy(true);
    setError('');
    setForget('');
    try { await invoke(action, id ? { id } : {}); }
    catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }

  if (independent) return <main className="app"><Independent onExit={() => setIndependent(false)} /></main>;

  return <main className={active && frame ? 'app mirroring' : 'app'}>
    <header className="topbar">
      <div className="wordmark"><span className="brand-icon"><MonitorSmartphone size={19} /></span>PocketPane</div>
      {active || pairing
        ? <button className="button" disabled={busy} onClick={() => command(active ? 'disconnect_phone' : 'cancel_pairing')}>
            <X size={15} />{active ? 'Disconnect' : 'Cancel'}</button>
        : <div className="mode-buttons">
            <button className="button" disabled={busy || !isTauri()} onClick={() => setIndependent(true)}>
              <MonitorSmartphone size={16} />Independent apps</button>
            <button className="button primary" disabled={busy || !status} onClick={() => command('pair_phone')}>
              <QrCode size={16} />Pair new device</button>
          </div>}
    </header>
    <section className="section-heading">
      <h1>{active ? active.name || 'Android' : pairing ? 'Pair your phone' : 'My devices'}</h1>
      {!active && <p>Join your phone’s hotspot or use the same Wi-Fi to mirror with the Android app. For separate app windows, connect a USB data cable and choose Independent apps.</p>}
    </section>
    {error && <p className="notice" role="alert">{error} {isTauri() && <button className="button" onClick={() => retry(n => n + 1)}>Retry</button>}</p>}
    {status && <section className="device-panel">
      {active ? frame
        ? status.controlId !== null && catalog
          ? <Workspace key={status.controlId} controlId={status.controlId} frame={frame} catalog={catalog} />
          : <div className="screen"><img src={frame} alt="Live Android phone screen" /></div>
        : <div className="empty"><Smartphone className="empty-icon" /><h2>Approve on your phone</h2>
            <p>Choose Share screen and allow control on Android to launch apps and use your mouse and keyboard. Or choose view only. Confirm Android’s screen-sharing prompt.</p></div>
      : pairing ? <div className="empty">
          {pairing.otp ? <><h2>Verify on your phone</h2><p>Enter this code in PocketPane on Android. Don’t share it with anyone else.</p>
            <strong className="otp">{pairing.otp}</strong></>
          : <><h2>Scan with PocketPane on Android</h2><p>Tap Scan QR code and point the camera at this square.</p>
            <img className="qr" src={'data:image/svg+xml;base64,' + pairing.qr} alt="Single-use pairing QR code" /></>}
          <p>Expires in {pairing.seconds}s</p>
        </div>
      : status.devices.length ? status.devices.map(device =>
          <div className="device" key={device.id}>
            <Smartphone size={24} />
            <div className="identity"><strong>{device.name || 'Android'}</strong>
              <p className={device.online ? 'online' : ''}>{device.online ? 'Online' : 'Offline'} · {device.id.slice(0,8)}</p></div>
            {forget === device.id ? <>
              <button className="button" onClick={() => setForget('')}>Cancel</button>
              <button className="button" disabled={busy} onClick={() => command('forget_phone', device.id)}>Confirm forget</button>
            </> : <>
              <button className="button" onClick={() => setForget(device.id)}>Forget</button>
              <button className="button primary" disabled={!device.online || busy} onClick={() => command('connect_phone', device.id)}>Start mirroring</button>
            </>}
          </div>)
      : <div className="empty"><span className="empty-icon"><QrCode size={32} /></span>
          <h2>Pair your first Android phone</h2><p>Choose Pair new device, scan the QR code and enter a six-digit code. Your phone will reconnect automatically next time.</p></div>}
    </section>}
    {status?.message && <p role="status" className="notice">{status.message}</p>}
    {status?.discoveryWarning && <p className="notice">Bonjour unavailable. If the Mac’s address changes, pair again.</p>}
    {isTauri() && <Updates hidden={!!active || !!pairing} />}
  </main>;
}

createRoot(document.getElementById('root')!).render(<App />);
