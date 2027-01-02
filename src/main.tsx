import { invoke, isTauri } from '@tauri-apps/api/core';
import { ArrowRight, Cable, CircleHelp, Clock3, House, LayoutGrid, Monitor, MonitorSmartphone, Moon, Plus, QrCode, Settings2, ShieldCheck, Smartphone, Sun, Trash2, Wifi, X } from 'lucide-react';
import { memo, useCallback, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { version } from '../package.json';
import Workspace, { type Catalog } from './Workspace';
import Updates from './Updates';
import Independent from './Independent';
import './styles.css';

interface Device { id: string; name: string; online: boolean }
interface Status {
  enabled: boolean;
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

const UsbWorkspace = memo(Independent);
const pages = {
  home: ['Overview', House], apps: ['Independent apps', LayoutGrid], mirror: ['Screen mirroring', MonitorSmartphone],
  help: ['Quick guide', CircleHelp], settings: ['Settings', Settings2],
} as const;
type Page = keyof typeof pages;
const themes = { system: Monitor, light: Sun, dark: Moon };
type Theme = keyof typeof themes;

function Appearance() {
  const [choice, setChoice] = useState<Theme>(() => {
    const saved = localStorage.getItem('appearance');
    return saved === 'light' || saved === 'dark' ? saved : 'system';
  });
  useEffect(() => {
    const system = matchMedia('(prefers-color-scheme: dark)');
    const apply = () => { document.documentElement.dataset.theme = choice === 'system' ? system.matches ? 'dark' : 'light' : choice; };
    apply();
    system.addEventListener('change', apply);
    localStorage.setItem('appearance', choice);
    return () => system.removeEventListener('change', apply);
  }, [choice]);
  return <section className="panel setting"><div><h2>Appearance</h2><p>Choose how PocketPane looks on this Mac.</p></div>
    <div className="segments" aria-label="Appearance">{(Object.keys(themes) as Theme[]).map(name => {
      const Icon = themes[name];
      return <button key={name} aria-pressed={choice === name} onClick={() => setChoice(name)}><Icon size={15} />{name}</button>;
    })}</div>
  </section>;
}

function Guide() {
  return <div className="stack">
    <section className="panel setup-panel"><h2><Cable />Independent apps</h2>
      <ol className="steps"><li>Enable USB debugging in Developer options. Connect the phone with a USB data cable.</li>
        <li>Choose Independent apps, install the tools, then start a USB session. Approve only your own Mac.</li>
        <li>Choose Load apps, then select an icon. If tabs are unavailable, use separate windows.</li></ol>
      <p>USB debugging grants broad access. Turn it off when finished. You don’t need the Android companion for this mode.</p>
    </section>
    <section className="panel setup-panel"><h2><Wifi />Screen mirroring</h2>
      <p>Open PocketPane on both devices on the same private Wi-Fi or hotspot. On the Mac, open Screen mirroring and choose Enable Wi-Fi mirroring. Choose Pair new device and scan the QR code on Android. Enter the six-digit code, then choose Start mirroring on the Mac.</p>
      <p>Approve sharing on your phone each time. If Play Protect blocks the companion, don’t bypass the warning.</p>
    </section>
    <section className="panel setup-panel"><h2>Keyboard shortcuts</h2>
      <div className="shortcut">Search apps <kbd>⌘ F</kbd></div><div className="shortcut">Open selected app <kbd>Enter</kbd></div>
      <div className="shortcut">Switch Independent Apps tabs <kbd>⌘ 1–3</kbd></div>
      <div className="shortcut">Android Back with the display focused <kbd>Esc</kbd></div>
      <div className="shortcut">Android Home in controlled mirroring <kbd>⌃ H</kbd></div>
    </section>
  </div>;
}

function App() {
  const [status, setStatus] = useState<Status>();
  const [page, setPage] = useState<Page>('home');
  const [usbSession, setUsbSession] = useState(false);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [frame, setFrame] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [forget, setForget] = useState('');
  const [attempt, retry] = useState(0);
  const [hasUpdate, setHasUpdate] = useState(false);
  const pairing = status?.pairing;
  const session = usbSession ? 'usb' : status?.active ? 'sharing' : pairing ? 'pairing' : page;
  useEffect(() => { window.scrollTo(0, 0); setForget(''); }, [session]);
  const active = status?.devices.find(d => d.id === status.active);
  const online = status?.devices.filter(d => d.online).length ?? 0;
  const home = useCallback(() => setPage('home'), []);
  const nav = (key: Page) => {
    const [title, Icon] = pages[key];
    return <button title={title} aria-label={title} aria-current={page === key ? 'page' : undefined} disabled={busy || (key === 'apps' && !isTauri())}
      onClick={() => {
        if (key !== 'mirror' && status?.enabled) void command('disable_mirroring', undefined, key);
        else setPage(key);
      }}><Icon size={18} /><span>{title}</span>
      {key === 'settings' && hasUpdate && <i className="update-dot" title="Update available" />}</button>;
  };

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
        if (next.enabled) timer = window.setTimeout(refresh, next.active ? 125 : 400);
      } catch (e) { if (!stopped) setError(String(e)); }
    }
    setError('');
    if (!isTauri()) setError('Open the PocketPane desktop app to pair your phone.');
    else void refresh().finally(() => { if (!stopped) setBusy(false); });
    return () => { stopped = true; window.clearTimeout(timer); };
  }, [attempt]);

  async function command(action: string, id?: string, nextPage?: Page) {
    setBusy(true);
    setError('');
    setForget('');
    try {
      await invoke(action, id ? { id } : {});
      // Catch up before allowing another action, including opening the USB workspace.
      if (nextPage) setPage(nextPage);
      retry(n => n + 1);
    } catch (e) { setError(String(e)); setBusy(false); }
  }

  const mirrorActions = status?.enabled
    ? <div className="step-buttons"><button className="button" disabled={busy} onClick={() => command('disable_mirroring')}>Turn off mirroring</button>
        <button className="button primary" disabled={busy} onClick={() => command('pair_phone')}><Plus size={16} />Pair new device</button></div>
    : <button className="button primary" disabled={busy || !status} onClick={() => command('enable_mirroring')}><Wifi size={16} />Enable Wi-Fi mirroring</button>;
  const networkPage = page === 'home' || page === 'mirror';
  const focused = !!active || !!pairing;
  return <div className={focused || usbSession ? 'shell focused' : 'shell'}>
    <aside className="sidebar">
      <div className="wordmark"><span className="brand-icon" /><span>PocketPane</span></div>
      <nav aria-label="Workspace"><div className="overline">Workspace</div>{nav('home')}{nav('apps')}{nav('mirror')}</nav>
      <nav aria-label="Preferences">{nav('help')}{nav('settings')}</nav>
      <div className="about"><Monitor size={17} /><div>This Mac<small>PocketPane {version}</small></div></div>
    </aside>
    <main className={`app ${active ? 'mirroring' : pairing ? 'pairing' : page}`}>
      {focused ? <header className="session-bar">
        <span className="brand-icon" /><div className="identity"><strong>{active ? active.name || 'Android' : 'Pair your phone'}</strong>
          <p>{active ? !frame ? 'Waiting for approval' : catalog ? 'Screen sharing · Control enabled' : 'Screen sharing · View only' : 'Screen mirroring'}</p></div>
        <button className="button" disabled={busy} onClick={() => command(active ? 'disconnect_phone' : 'cancel_pairing')}><X size={15} />{active ? 'Disconnect' : 'Cancel'}</button>
      </header> : page !== 'apps' && <header className="page-heading"><div><h1>{pages[page][0]}</h1>
        <p>{{home: 'Choose how to use your Android phone on this Mac.', mirror: 'Share your phone screen over Wi-Fi or a personal hotspot.', settings: 'Manage your Mac app preferences.', help: 'Connect your phone and learn the controls.'}[page]}</p></div>
        {page === 'mirror' && mirrorActions}</header>}
      {error && (focused || networkPage) && <p className="notice" role="alert">{error} {isTauri() && <button className="button" onClick={() => retry(n => n + 1)}>Retry</button>}</p>}
      {active ? frame ? status?.controlId != null && catalog
        ? <Workspace key={status.controlId} controlId={status.controlId} frame={frame} catalog={catalog} />
        : <div className="screen"><img src={frame} alt="Live Android phone screen" /></div>
        : <div className="empty"><span className="empty-icon"><Smartphone /></span><h2>Approve on your phone</h2><p>Choose view only or allow control, then confirm Android’s screen-sharing prompt.</p></div>
      : pairing ? <section className="panel pair-card">
        <div className="pair-copy"><div className="overline">Step {pairing.otp ? 2 : 1} of 2</div>
          <h1>{pairing.otp ? 'Verify your Mac' : 'Scan the QR code'}</h1>
          <p>{pairing.otp ? 'Enter these six digits in PocketPane on your phone. Don’t share them with anyone else.' : 'Connect both devices to the same Wi-Fi or hotspot. Open PocketPane on Android and tap Scan QR code.'}</p>
          <span className="badge"><Clock3 size={14} />Expires in {pairing.seconds}s</span></div>
        {pairing.otp ? <strong className="otp">{pairing.otp}</strong> : pairing.qr && <img className="qr" src={'data:image/svg+xml;base64,' + pairing.qr} alt="Single-use pairing QR code" />}
      </section> : page === 'apps' ? <UsbWorkspace onExit={home} usbSession={usbSession} setUsbSession={setUsbSession} /> : page === 'help' ? <Guide /> : networkPage && <>
        {page === 'home' ? <div className="mode-grid">
          <button className="panel mode" aria-label="Open independent apps" disabled={busy || !isTauri()} onClick={() => setPage('apps')}>
            <span className="art windows" /><span className="mode-detail"><span className="mode-title">Independent apps <ArrowRight size={18} /></span>
              <span className="description">Open Android apps in tabs or windows without installing PocketPane on your phone.</span><span className="tag"><Cable size={14} />USB cable</span></span>
          </button>
          <button className="panel mode" disabled={busy} onClick={() => setPage('mirror')}>
            <span className="art wireless" /><span className="mode-detail"><span className="mode-title">Screen mirroring <ArrowRight size={18} /></span>
              <span className="description">Share your phone screen over Wi-Fi, with optional mouse and keyboard control.</span><span className="tag"><Wifi size={14} />Wi-Fi or hotspot</span></span>
          </button>
        </div> : <section className="panel setup-panel"><h2><QrCode />Connect over Wi-Fi</h2>
          <ol className="steps"><li>Open PocketPane on Android and connect both devices to the same private network.</li><li>Enable Wi-Fi mirroring on this Mac. For a new phone, choose Pair new device, scan the QR code, and enter the six digits shown on this Mac.</li><li>Start mirroring below and approve each session on your phone.</li></ol>
          <p>Wi-Fi mirroring is off by default and turns off when you leave this screen.</p></section>}
        {page === 'mirror' && status?.enabled && <><div className="section-title"><h2>Paired phones</h2><span>{online} online</span></div>
        <section className="panel device-panel">
          {status?.devices.length ? status.devices.map(device => <div className="device" key={device.id}>
            <span className="tile"><Smartphone size={22} /></span>
            <div className="identity"><strong>{device.name || 'Android'}</strong>
              <p><span className={device.online ? 'online' : ''}>{device.online ? 'Online' : 'Offline'}</span> · {device.id.slice(0, 8)}</p></div>
            {forget === device.id ? <><button className="button" onClick={() => setForget('')}>Cancel</button>
              <button className="button danger" disabled={busy} onClick={() => command('forget_phone', device.id)}>Confirm forget</button></> : <>
              <button className="button" disabled={!device.online || busy} onClick={() => command('connect_phone', device.id)}>Start mirroring</button>
              <button className="icon-button" title="Forget phone" aria-label={`Forget ${device.name || 'Android'}`} onClick={() => setForget(device.id)}><Trash2 size={16} /></button></>}
          </div>) : <div className="device"><span className="tile"><Smartphone size={22} /></span><div className="identity"><strong>No paired phones yet</strong>
            <p>Pair a phone for wireless mirroring. USB apps don’t need pairing.</p></div></div>}
        </section></>}
        {status?.message && <p role="status" className="notice">{status.message}</p>}
        {status?.discoveryWarning && <p className="notice">Bonjour unavailable. If the Mac’s address changes, pair again.</p>}
        <p className="privacy"><ShieldCheck size={15} />Local connections only · No cloud relay</p>
      </>}
      <div className="stack" hidden={focused || page !== 'settings'}>
        <Appearance />
        <section className="panel setup-panel"><h2>Software updates</h2>{isTauri() && <Updates hidden={focused || page !== 'settings'} onAvailable={setHasUpdate} />}</section>
        <section className="panel setup-panel"><h2><ShieldCheck />Privacy & access</h2><p>Mirroring requires approval on your phone. Stop sharing or lock your phone to end it.</p>
          <p>USB debugging is separate from mirroring. Turn it off on Android when you’re finished, even after exiting PocketPane.</p></section>
      </div>
    </main>
  </div>;
}

createRoot(document.getElementById('root')!).render(<App />);
