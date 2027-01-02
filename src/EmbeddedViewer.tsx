import { Channel, invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import type { PointerEvent } from 'react';

export function supportsViewer() {
  return typeof VideoDecoder !== 'undefined' && typeof EncodedVideoChunk !== 'undefined';
}

export function createViewer(audio: boolean, status: (message: string) => void, ended: (message?: string) => void, refreshVideo: () => void) {
  let target: HTMLCanvasElement | null = null;
  let context: CanvasRenderingContext2D | null = null;
  let latestFrame: VideoFrame | null = null;
  let paintFrame = 0, visible = false;
  let gotFrame = false, closed = false, waitingForKey = true;
  let codec = '';
  let lastRefresh = -Infinity;
  let width = 0, height = 0, configuration = new Uint8Array();
  let sound: AudioContext | undefined;
  let nextAudio = 0;
  if (audio) {
    try { sound = new AudioContext({ sampleRate: 48000 }); void sound.resume().catch(() => {}); }
    catch { status('Mac audio is unavailable.'); }
  }
  function schedulePaint() {
    if (closed || !visible || !target || !latestFrame || paintFrame) return;
    // Keep at most one decoded frame waiting. Never paint frames in hidden tabs.
    paintFrame = requestAnimationFrame(() => {
      paintFrame = 0;
      if (!visible || !target || !latestFrame || !context) return;
      const frame = latestFrame;
      latestFrame = null;
      try {
        if (target.width !== frame.displayWidth || target.height !== frame.displayHeight) {
          target.width = frame.displayWidth; target.height = frame.displayHeight;
        }
        context.drawImage(frame, 0, 0);
        if (!gotFrame) { gotFrame = true; status(''); }
      } finally { frame.close(); }
    });
  }
  function decoderFailed() {
    if (!closed) { status('This Mac could not decode the app display. Try opening it in a separate window.'); ended(); }
  }
  const decoder = new VideoDecoder({
    output(frame) {
      if (closed) { frame.close(); return; }
      latestFrame?.close();
      latestFrame = frame;
      schedulePaint();
    },
    error: decoderFailed,
  });
  function receive(packet: ArrayBuffer) {
    if (closed) return;
    const data = new Uint8Array(packet);
    const kind = data[0];
    if (kind === 5) { ended(); return; }
    if (kind === 7) {
      ended('PocketPane could not verify the ADB process for this tab. Stop the ADB server started by another Android debugging tool before retrying, or open the app in a separate window.');
      return;
    }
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
      // Buffer again only after an underrun. Otherwise preserve one continuous clock.
      const at = nextAudio > start + .005 ? nextAudio : start + .045;
      source.start(at); nextAudio = at + buffer.duration;
      return;
    }
    try {
      if (kind === 1) {
        configuration = data.slice(9);
        // Derive the codec profile and level from the Annex B SPS.
        for (let i = 2; i + 4 < configuration.length; i++) {
          if (configuration[i - 2] === 0 && configuration[i - 1] === 0 && configuration[i] === 1 && (configuration[i + 1] & 31) === 7) {
            const nextCodec = 'avc1.' + Array.from(configuration.slice(i + 2, i + 5), byte => byte.toString(16).padStart(2, '0')).join('');
            if (decoder.state !== 'configured' || codec !== nextCodec) {
              codec = nextCodec;
              decoder.configure({ codec, optimizeForLatency: true });
            }
            waitingForKey = true;
            return;
          }
        }
        return;
      }
      if ((kind !== 2 && kind !== 3) || decoder.state !== 'configured' || !width || !height) return;
      if (decoder.decodeQueueSize > 8) {
        decoder.reset();
        decoder.configure({ codec, optimizeForLatency: true });
        waitingForKey = true;
      }
      if (waitingForKey && kind !== 2) {
        const now = performance.now();
        if (now - lastRefresh > 1500) { lastRefresh = now; refreshVideo(); }
        return;
      }
      waitingForKey = false;
      const header = kind === 2 ? configuration : new Uint8Array();
      const chunk = new Uint8Array(header.length + data.length - 9);
      chunk.set(header); chunk.set(data.subarray(9), header.length);
      decoder.decode(new EncodedVideoChunk({ type: kind === 2 ? 'key' : 'delta', timestamp: Number(view.getBigUint64(1) & ((1n << 61n) - 1n)), data: chunk }));
    } catch { decoderFailed(); }
  }
  return {
    stream: new Channel<ArrayBuffer>(receive),
    audioStream: new Channel<ArrayBuffer>(receive),
    attach(canvas: HTMLCanvasElement | null) {
      target = canvas; context = canvas?.getContext('2d', { alpha: false, desynchronized: true }) ?? null;
      schedulePaint();
    },
    setVisible(next: boolean) { visible = next; schedulePaint(); },
    size() { return { width, height }; },
    dispose() {
      if (closed) return;
      closed = true; target = null; context = null;
      cancelAnimationFrame(paintFrame);
      latestFrame?.close(); latestFrame = null;
      if (decoder.state !== 'closed') decoder.close();
      if (sound) void sound.close().catch(() => {});
    },
  };
}

export type Viewer = ReturnType<typeof createViewer>;
const androidKeys: Record<string, number> = { Escape: 4, ArrowUp: 19, ArrowDown: 20, ArrowLeft: 21, ArrowRight: 22, Tab: 61, Enter: 66, Backspace: 67, Delete: 112, Home: 122, End: 123 };

type Point = { x: number; y: number; width: number; height: number };
const clampScroll = (delta: number) => Math.round(Math.max(-32767, Math.min(32767, delta)));

export default function EmbeddedViewer({ id, label, viewer, active }: { id: string; label: string; viewer: Viewer; active: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const pointer = useRef<number | null>(null);
  const nextMove = useRef<Point | null>(null);
  const moveFrame = useRef(0);
  const [inputError, setInputError] = useState('');
  function send(input: Record<string, unknown>) {
    void invoke('independent_tab_input', { id, input }).catch(() => setInputError('USB input unavailable. Try reopening this app.'));
  }
  function position(event: { currentTarget: HTMLCanvasElement; clientX: number; clientY: number }): Point | null {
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
  useEffect(() => {
    viewer.attach(canvas.current);
    return () => viewer.attach(null);
  }, [viewer]);
  useEffect(() => {
    viewer.setVisible(active);
    return () => viewer.setVisible(false);
  }, [viewer, active]);
  useEffect(() => {
    const element = canvas.current;
    if (!element || !active) return;
    let frame = 0, horizontal = 0, vertical = 0;
    let point: Point | null = null;
    function wheel(event: WheelEvent) {
      if (!element || event.ctrlKey || event.metaKey) return; // Preserve desktop zoom gestures.
      const next = position({ currentTarget: element, clientX: event.clientX, clientY: event.clientY });
      if (!next) return;
      event.preventDefault();
      point = next;
      const sensitivity = event.deltaMode === 1 ? 500 : 35;
      horizontal -= event.deltaX * sensitivity; vertical -= event.deltaY * sensitivity;
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (point) send({ type: 'scroll', ...point, horizontal: clampScroll(horizontal), vertical: clampScroll(vertical) });
        horizontal = 0; vertical = 0; point = null;
      });
    }
    element.addEventListener('wheel', wheel, { passive: false });
    return () => { element.removeEventListener('wheel', wheel); cancelAnimationFrame(frame); cancelAnimationFrame(moveFrame.current); moveFrame.current = 0; nextMove.current = null; };
  }, [id, viewer, active]);
  function finishTouch(event: PointerEvent<HTMLCanvasElement>) {
    if (pointer.current !== event.pointerId) return;
    pointer.current = null; nextMove.current = null;
    cancelAnimationFrame(moveFrame.current); moveFrame.current = 0;
    touch(event, 1);
  }
  return <>
    <canvas ref={canvas} className="app-display" tabIndex={0} aria-label={`${label} Android display`}
      onPointerDown={event => {
        if (event.button !== 0 || pointer.current !== null) return;
        pointer.current = event.pointerId;
        event.currentTarget.focus(); event.currentTarget.setPointerCapture(event.pointerId); touch(event, 0);
      }}
      onPointerMove={event => {
        if (pointer.current !== event.pointerId) return;
        nextMove.current = position(event);
        if (moveFrame.current) return;
        moveFrame.current = requestAnimationFrame(() => {
          moveFrame.current = 0;
          if (nextMove.current) send({ type: 'touch', action: 2, ...nextMove.current });
          nextMove.current = null;
        });
      }}
      onPointerUp={finishTouch}
      onPointerCancel={finishTouch}
      onLostPointerCapture={finishTouch}
      onKeyDown={event => {
        if (event.metaKey || event.ctrlKey || event.altKey || event.nativeEvent.isComposing || event.key === 'Tab') return;
        const code = androidKeys[event.key];
        if (code !== undefined) { event.preventDefault(); send({ type: 'key', code }); }
        else if (Array.from(event.key).length === 1) { event.preventDefault(); send({ type: 'text', text: event.key }); }
      }} />
    {inputError && <p role="status">{inputError}</p>}
  </>;
}
