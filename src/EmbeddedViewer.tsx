import { Channel, invoke } from '@tauri-apps/api/core';
import { useRef, useState } from 'react';
import type { PointerEvent } from 'react';

export function supportsViewer() {
  return typeof VideoDecoder !== 'undefined' && typeof EncodedVideoChunk !== 'undefined';
}

export function createViewer(audio: boolean, status: (message: string) => void, ended: () => void) {
  let target: HTMLCanvasElement | null = null;
  const lastFrame = document.createElement('canvas');
  let gotFrame = false, closed = false, waitingForKey = true;
  let width = 0, height = 0, configuration = new Uint8Array();
  let sound: AudioContext | undefined;
  let nextAudio = 0;
  if (audio) {
    try { sound = new AudioContext({ sampleRate: 48000 }); void sound.resume().catch(() => {}); }
    catch { status('Mac audio is unavailable.'); }
  }
  function draw(canvas: HTMLCanvasElement) {
    if (!gotFrame) return;
    if (canvas.width !== lastFrame.width || canvas.height !== lastFrame.height) {
      canvas.width = lastFrame.width; canvas.height = lastFrame.height;
    }
    canvas.getContext('2d')?.drawImage(lastFrame, 0, 0);
  }
  function decoderFailed() {
    if (!closed) { status('This Mac could not decode the app display. Try opening it in a separate window.'); ended(); }
  }
  const decoder = new VideoDecoder({
    output(frame) {
      try {
        if (closed) return;
        if (!target || !gotFrame) {
          if (lastFrame.width !== frame.displayWidth || lastFrame.height !== frame.displayHeight) {
            lastFrame.width = frame.displayWidth; lastFrame.height = frame.displayHeight;
          }
          lastFrame.getContext('2d')?.drawImage(frame, 0, 0);
        }
        if (!gotFrame) { gotFrame = true; status(''); }
        if (target) {
          if (target.width !== frame.displayWidth || target.height !== frame.displayHeight) {
            target.width = frame.displayWidth; target.height = frame.displayHeight;
          }
          target.getContext('2d')?.drawImage(frame, 0, 0);
        }
      } finally { frame.close(); }
    },
    error: decoderFailed,
  });
  const stream = new Channel<ArrayBuffer>(packet => {
    if (closed) return;
    const data = new Uint8Array(packet);
    const kind = data[0];
    if (kind === 5) { status('The Android display closed or could not start. Try a separate window.'); ended(); return; }
    if (kind === 6) { status('Android audio could not be captured.'); return; }
    if (data.length < 9) return;
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    if (kind === 0) {
      width = view.getUint32(1); height = view.getUint32(5);
      if (!width || !height || width > 4096 || height > 4096) { decoderFailed(); return; }
      return;
    }
    if (kind === 4 && sound) {
      // scrcpy RAW is interleaved little-endian stereo PCM, 48 kHz.
      const start = sound.currentTime;
      if (sound.state !== 'running' || nextAudio > start + .2) return;
      const count = Math.floor((data.length - 9) / 4);
      if (!count) return;
      const buffer = sound.createBuffer(2, count, 48000);
      for (let channel = 0; channel < 2; channel++) {
        const pcm = buffer.getChannelData(channel);
        for (let i = 0; i < count; i++) pcm[i] = view.getInt16(9 + i * 4 + channel * 2, true) / 32768;
      }
      const source = sound.createBufferSource();
      source.buffer = buffer; source.connect(sound.destination);
      const at = Math.max(nextAudio, start + .035);
      source.start(at); nextAudio = at + buffer.duration;
      return;
    }
    try {
      if (kind === 1) {
        configuration = data.slice(9);
        // Derive the codec profile and level from the Annex B SPS.
        for (let i = 2; i + 4 < configuration.length; i++) {
          if (configuration[i - 2] === 0 && configuration[i - 1] === 0 && configuration[i] === 1 && (configuration[i + 1] & 31) === 7) {
            const codec = 'avc1.' + Array.from(configuration.slice(i + 2, i + 5), byte => byte.toString(16).padStart(2, '0')).join('');
            decoder.configure({ codec, optimizeForLatency: true });
            waitingForKey = true;
            return;
          }
        }
        return;
      }
      if ((kind !== 2 && kind !== 3) || decoder.state !== 'configured' || !width || !height) return;
      if (decoder.decodeQueueSize > 10) waitingForKey = true;
      if (waitingForKey && (kind !== 2 || decoder.decodeQueueSize > 4)) return;
      waitingForKey = false;
      const header = kind === 2 ? configuration : new Uint8Array();
      const chunk = new Uint8Array(header.length + data.length - 9);
      chunk.set(header); chunk.set(data.subarray(9), header.length);
      decoder.decode(new EncodedVideoChunk({ type: kind === 2 ? 'key' : 'delta', timestamp: Number(view.getBigUint64(1) & ((1n << 61n) - 1n)), data: chunk }));
    } catch { decoderFailed(); }
  });
  return {
    stream,
    attach(canvas: HTMLCanvasElement | null) { if (canvas && canvas !== target) draw(canvas); target = canvas; },
    size() { return { width, height }; },
    dispose() {
      if (closed) return;
      closed = true; target = null;
      if (decoder.state !== 'closed') decoder.close();
      if (sound) void sound.close().catch(() => {});
    },
  };
}

export type Viewer = ReturnType<typeof createViewer>;
const androidKeys: Record<string, number> = { Escape: 4, ArrowUp: 19, ArrowDown: 20, ArrowLeft: 21, ArrowRight: 22, Tab: 61, Enter: 66, Backspace: 67, Delete: 112, Home: 122, End: 123 };

export default function EmbeddedViewer({ id, label, viewer }: { id: string; label: string; viewer: Viewer }) {
  const pointer = useRef<number | null>(null);
  const lastMove = useRef(0);
  const [inputError, setInputError] = useState('');
  function send(input: Record<string, unknown>) {
    void invoke('independent_tab_input', { id, input }).catch(() => setInputError('USB input unavailable. Try reopening this app.'));
  }
  function position(event: { currentTarget: HTMLCanvasElement; clientX: number; clientY: number }) {
    const { width, height } = viewer.size();
    const box = event.currentTarget.getBoundingClientRect();
    if (!width || !height || !box.width || !box.height) return null;
    const x = Math.max(0, Math.min(width - 1, Math.floor((event.clientX - box.left) / box.width * width)));
    const y = Math.max(0, Math.min(height - 1, Math.floor((event.clientY - box.top) / box.height * height)));
    return { x, y, width, height };
  }
  function touch(event: PointerEvent<HTMLCanvasElement>, action: number) {
    const point = position(event);
    if (point) send({ type: 'touch', action, ...point });
  }
  return <>
    <canvas ref={viewer.attach} className="app-display" tabIndex={0} aria-label={`${label} Android display`}
      onPointerDown={event => {
        if (event.button !== 0 || pointer.current !== null) return;
        pointer.current = event.pointerId;
        event.currentTarget.focus(); event.currentTarget.setPointerCapture(event.pointerId); touch(event, 0);
      }}
      onPointerMove={event => {
        if (pointer.current !== event.pointerId || performance.now() - lastMove.current < 24) return;
        lastMove.current = performance.now(); touch(event, 2);
      }}
      onPointerUp={event => { if (pointer.current === event.pointerId) { pointer.current = null; touch(event, 1); } }}
      onPointerCancel={event => { if (pointer.current === event.pointerId) { pointer.current = null; touch(event, 1); } }}
      onWheel={event => {
        const point = position(event);
        const axis = (delta: number) => Math.round(Math.max(-32767, Math.min(32767, -delta * (event.deltaMode === 1 ? 500 : 35))));
        if (point) send({ type: 'scroll', ...point, vertical: axis(event.deltaY), horizontal: axis(event.deltaX) });
      }}
      onKeyDown={event => {
        if (event.metaKey || event.ctrlKey || event.altKey || event.nativeEvent.isComposing || event.key === 'Tab') return;
        const code = androidKeys[event.key];
        if (code !== undefined) { event.preventDefault(); send({ type: 'key', code }); }
        else if (Array.from(event.key).length === 1) { event.preventDefault(); send({ type: 'text', text: event.key }); }
      }} />
    {inputError && <p role="status">{inputError}</p>}
  </>;
}
