import { version as current } from '../package.json';
import { invoke } from '@tauri-apps/api/core';
import { useCallback, useEffect, useRef, useState } from 'react';

export default function Updates({ hidden, onAvailable }: { hidden: boolean; onAvailable: (available: boolean) => void }) {
  const [version, setVersion] = useState<string | null>(null);
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const pending = useRef(false);
  const check = useCallback(async (manual: boolean) => {
    if (pending.current) return;
    pending.current = true;
    setBusy(true);
    if (manual) setMessage('Checking GitHub…');
    try {
      const next = await invoke<string | null>('check_update');
      setVersion(next);
      setMessage(!next && manual ? 'You’re up to date.' : '');
    } catch (error) {
      // Offline mirroring should not show an update error at startup.
      if (manual) setMessage(String(error));
    } finally { pending.current = false; setBusy(false); }
  }, []);
  useEffect(() => {
    void check(false);
    const timer = window.setInterval(() => void check(false), 6 * 60 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [check]);
  async function install() {
    if (!version || pending.current) return;
    pending.current = true;
    setBusy(true);
    setMessage('Downloading and verifying the update…');
    try { await invoke('install_update', { version }); }
    catch (error) {
      setMessage(String(error));
      setVersion(null);
      pending.current = false;
      setBusy(false);
    }
  }
  useEffect(() => { onAvailable(!!version); }, [version, onAvailable]);
  if (hidden) return null;
  return <footer className="updates">
    <span role="status">{message || (version ? `PocketPane ${version} is available` : `PocketPane ${current}`)}</span>
    <button className={version ? 'button primary' : 'button'} disabled={busy}
      onClick={() => version ? install() : check(true)}>
      {version ? 'Update and restart' : 'Check for updates'}
    </button>
  </footer>;
}
