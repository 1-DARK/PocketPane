import { invoke, isTauri } from '@tauri-apps/api/core';
import { ArrowUpRight, Smartphone, Wifi, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles.css';

type Phase = 'idle' | 'connecting' | 'awaiting_approval' | 'sharing' | 'ended';

interface SessionStatus {
  phase: Phase;
  frameId: number;
  frame: string | null;
  message: string | null;
}

function App() {
  const [phase, setPhase] = useState<Phase>('idle');
  const [frame, setFrame] = useState<string | null>(null);
  const [address, setAddress] = useState('');
  const [manual, setManual] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const desktop = isTauri();
  const afterFrame = useRef(0);
  const requestVersion = useRef(0);
  const changingConnection = useRef(false);
  const active = phase === 'connecting' || phase === 'awaiting_approval' || phase === 'sharing';

  useEffect(() => {
    if (!desktop) return;
    let stopped = false;
    let timer: number | undefined;

    async function poll() {
      const version = requestVersion.current;
      try {
        const result = await invoke<SessionStatus>('session_status', { lastFrame: afterFrame.current });
        if (stopped || changingConnection.current || version !== requestVersion.current) return;
        setPhase(result.phase);
        setMessage(result.message);
        if (result.frame) {
          afterFrame.current = result.frameId;
          setFrame('data:image/jpeg;base64,' + result.frame);
        } else if (result.phase !== 'sharing') {
          setFrame(null);
        }
      } catch (caught) {
        if (!stopped && version === requestVersion.current) {
          setError(typeof caught === 'string' ? caught : 'Could not read the current connection.');
        }
      } finally {
        if (!stopped) timer = window.setTimeout(() => void poll(), 125);
      }
    }

    void poll();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [desktop]);

  async function connect() {
    const version = ++requestVersion.current;
    changingConnection.current = true;
    setPhase('connecting');
    setError(null);
    setMessage(null);
    try {
      await invoke('connect_phone', { address: manual ? address : null });
    } catch (caught) {
      if (version !== requestVersion.current) return;
      setPhase('idle');
      setError(typeof caught === 'string' ? caught : 'Could not start the hotspot connection.');
    } finally {
      if (version === requestVersion.current) changingConnection.current = false;
    }
  }

  async function disconnect() {
    const version = ++requestVersion.current;
    changingConnection.current = true;
    try {
      await invoke('disconnect_phone');
      setFrame(null);
      setPhase('idle');
      setMessage(null);
      setError(null);
    } catch (caught) {
      setError(typeof caught === 'string' ? caught : 'Could not close the connection.');
    } finally {
      if (version === requestVersion.current) changingConnection.current = false;
    }
  }

  return (
    <main className="app">
      <header className="topbar">
        <div className="wordmark"><span className="brand-icon"><Smartphone size={18} /></span>PocketPane</div>
        {active && <button className="button" onClick={() => void disconnect()}><X size={15} /> Disconnect</button>}
      </header>
      <section aria-labelledby="page-title">
        <div className="section-heading">
          <h1 id="page-title">{phase === 'sharing' ? 'Your Android screen' : 'Connect your phone'}</h1>
          <p>{phase === 'sharing' ? 'Sharing over your Android hotspot.' : 'Share your screen over your Android phone’s hotspot.'}</p>
        </div>
        <div className="device-panel">
          {frame && phase === 'sharing'
            ? <div className="screen"><img src={frame} alt="Live Android phone screen" /></div>
            : <div className="empty">
                <span className="empty-icon"><Wifi size={32} /></span>
                {phase === 'awaiting_approval' ? (
                  <>
                    <h2>Approve on your phone</h2>
                    <p role="status">Open PocketPane on Android, then allow this connection and confirm screen sharing.</p>
                  </>
                ) : phase === 'connecting' ? (
                  <>
                    <h2>Looking for your phone</h2>
                    <p role="status">Keep PocketPane open on Android.</p>
                  </>
                ) : (
                  <>
                    <h2>{phase === 'ended' ? 'Connection closed' : 'Join your phone’s hotspot'}</h2>
                    <ol className="connection-steps">
                      <li>Turn on the hotspot on your Android phone.</li>
                      <li>Connect this Mac to the hotspot in Wi-Fi settings.</li>
                      <li>Open the PocketPane app on your phone.</li>
                    </ol>
                    <form onSubmit={(event) => { event.preventDefault(); void connect(); }}>
                      {manual && <label className="address">Phone address
                        <input required placeholder="192.168.43.1" value={address} spellCheck={false}
                          autoComplete="off" onChange={(event) => setAddress(event.target.value)} />
                      </label>}
                      <button className="button primary" disabled={!desktop}><ArrowUpRight size={16} /> Connect to phone</button>
                    </form>
                    {desktop && <button className="text-button" onClick={() => setManual(!manual)} aria-expanded={manual}>
                      {manual ? 'Find address automatically' : 'Enter phone address manually'}
                    </button>}
                  </>
                )}
                {!desktop && <p role="status">Open the desktop app to connect a phone.</p>}
                {(error || message) && <p className="notice" role="status">{error ?? message}</p>}
              </div>}
        </div>
      </section>
    </main>
  );
}

createRoot(document.getElementById('root')!).render(<App />);
