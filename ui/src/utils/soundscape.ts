export type SoundscapeChannelId = "brown" | "pink" | "rain" | "gamma40" | "alpha10";

export interface SoundscapeChannelMeta {
  id: SoundscapeChannelId;
  label: string;
  description: string;
  defaultVolume: number;
}

export interface SoundscapeChannelState {
  active: boolean;
  volume: number;
}

export const SOUNDSCAPE_CHANNELS: SoundscapeChannelMeta[] = [
  {
    id: "brown",
    label: "Brown Noise",
    description: "Deep low-frequency rumble for deep concentration",
    defaultVolume: 0.45,
  },
  {
    id: "pink",
    label: "Pink Noise",
    description: "Balanced 1/f spectrum masking distractions",
    defaultVolume: 0.35,
  },
  {
    id: "rain",
    label: "Rain Synthesis",
    description: "Procedural rainfall with gentle bandpass swell",
    defaultVolume: 0.5,
  },
  {
    id: "gamma40",
    label: "40Hz Gamma",
    description: "200Hz / 240Hz binaural beat for sharp focus",
    defaultVolume: 0.25,
  },
  {
    id: "alpha10",
    label: "10Hz Alpha",
    description: "200Hz / 210Hz binaural beat for calm flow state",
    defaultVolume: 0.25,
  },
];

interface ActiveChannelNodes {
  gainNode: GainNode;
  stop: () => void;
}

function createNoiseBuffer(
  ctx: AudioContext,
  type: "brown" | "pink" | "white",
  durationSeconds = 2
): AudioBuffer {
  const sampleRate = ctx.sampleRate;
  const length = Math.floor(sampleRate * durationSeconds);
  const buffer = ctx.createBuffer(2, length, sampleRate);

  for (let ch = 0; ch < 2; ch++) {
    const data = buffer.getChannelData(ch);
    if (type === "white") {
      for (let i = 0; i < length; i++) {
        data[i] = Math.random() * 2 - 1;
      }
    } else if (type === "brown") {
      let lastOut = 0;
      for (let i = 0; i < length; i++) {
        const white = Math.random() * 2 - 1;
        lastOut = (lastOut + 0.02 * white) / 1.02;
        data[i] = Math.max(-1, Math.min(1, lastOut * 3.5));
      }
    } else {
      // Paul Kellet's pink noise filter
      let b0 = 0;
      let b1 = 0;
      let b2 = 0;
      let b3 = 0;
      let b4 = 0;
      let b5 = 0;
      let b6 = 0;
      for (let i = 0; i < length; i++) {
        const white = Math.random() * 2 - 1;
        b0 = 0.99886 * b0 + white * 0.0555179;
        b1 = 0.99332 * b1 + white * 0.0750759;
        b2 = 0.96900 * b2 + white * 0.1538520;
        b3 = 0.86650 * b3 + white * 0.3104856;
        b4 = 0.55000 * b4 + white * 0.5329522;
        b5 = -0.7616 * b5 - white * 0.0168980;
        const pink = b0 + b1 + b2 + b3 + b4 + b5 + b6 + white * 0.5362;
        b6 = white * 0.115926;
        data[i] = Math.max(-1, Math.min(1, pink * 0.11));
      }
    }
  }

  return buffer;
}

export class SoundscapeMixer {
  private ctx: AudioContext | null = null;
  private masterGain: GainNode | null = null;
  private activeNodes = new Map<SoundscapeChannelId, ActiveChannelNodes>();
  private volumes = new Map<SoundscapeChannelId, number>();

  constructor() {
    for (const ch of SOUNDSCAPE_CHANNELS) {
      this.volumes.set(ch.id, ch.defaultVolume);
    }
  }

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!AudioCtx) return null;

    if (!this.ctx) {
      this.ctx = new AudioCtx();
      this.masterGain = this.ctx.createGain();
      this.masterGain.gain.value = 0.85;
      this.masterGain.connect(this.ctx.destination);
    }

    if (this.ctx.state === "suspended") {
      void this.ctx.resume().catch(() => {});
    }

    return this.ctx;
  }

  private startChannelNodes(id: SoundscapeChannelId, volume: number): void {
    const ctx = this.ensureContext();
    if (!ctx || !this.masterGain) return;

    this.stopChannel(id);

    const gainNode = ctx.createGain();
    const clampedVol = Math.max(0, Math.min(1, volume));

    if (id === "brown" || id === "pink") {
      const source = ctx.createBufferSource();
      source.buffer = createNoiseBuffer(ctx, id, 3);
      source.loop = true;

      gainNode.gain.setValueAtTime(clampedVol, ctx.currentTime);
      source.connect(gainNode);
      gainNode.connect(this.masterGain);
      source.start();

      this.activeNodes.set(id, {
        gainNode,
        stop: () => {
          try {
            source.stop();
            source.disconnect();
            gainNode.disconnect();
          } catch {}
        },
      });
      return;
    }

    if (id === "rain") {
      const source = ctx.createBufferSource();
      source.buffer = createNoiseBuffer(ctx, "pink", 3);
      source.loop = true;

      const bandpass = ctx.createBiquadFilter();
      bandpass.type = "bandpass";
      bandpass.frequency.setValueAtTime(1250, ctx.currentTime);
      bandpass.Q.setValueAtTime(0.65, ctx.currentTime);

      const lowpass = ctx.createBiquadFilter();
      lowpass.type = "lowpass";
      lowpass.frequency.setValueAtTime(2800, ctx.currentTime);

      // Gentle rain swell LFO modulating filter frequency
      const lfo = ctx.createOscillator();
      const lfoGain = ctx.createGain();
      lfo.frequency.setValueAtTime(0.14, ctx.currentTime);
      lfoGain.gain.setValueAtTime(220, ctx.currentTime);
      lfo.connect(lfoGain);
      lfoGain.connect(bandpass.frequency);

      gainNode.gain.setValueAtTime(clampedVol * 1.15, ctx.currentTime);
      source.connect(bandpass);
      bandpass.connect(lowpass);
      lowpass.connect(gainNode);
      gainNode.connect(this.masterGain);

      source.start();
      lfo.start();

      this.activeNodes.set(id, {
        gainNode,
        stop: () => {
          try {
            source.stop();
            lfo.stop();
            source.disconnect();
            lfo.disconnect();
            lfoGain.disconnect();
            bandpass.disconnect();
            lowpass.disconnect();
            gainNode.disconnect();
          } catch {}
        },
      });
      return;
    }

    // Binaural beats: 40Hz Gamma (200 / 240 Hz) or 10Hz Alpha (200 / 210 Hz)
    const beatHz = id === "gamma40" ? 40 : 10;
    const baseHz = 200;

    const leftOsc = ctx.createOscillator();
    const rightOsc = ctx.createOscillator();
    leftOsc.type = "sine";
    rightOsc.type = "sine";
    leftOsc.frequency.setValueAtTime(baseHz, ctx.currentTime);
    rightOsc.frequency.setValueAtTime(baseHz + beatHz, ctx.currentTime);

    const merger = ctx.createChannelMerger(2);
    leftOsc.connect(merger, 0, 0);
    rightOsc.connect(merger, 0, 1);

    // Keep sine binaural beats gentle
    gainNode.gain.setValueAtTime(clampedVol * 0.28, ctx.currentTime);
    merger.connect(gainNode);
    gainNode.connect(this.masterGain);

    leftOsc.start();
    rightOsc.start();

    this.activeNodes.set(id, {
      gainNode,
      stop: () => {
        try {
          leftOsc.stop();
          rightOsc.stop();
          leftOsc.disconnect();
          rightOsc.disconnect();
          merger.disconnect();
          gainNode.disconnect();
        } catch {}
      },
    });
  }

  public setChannelVolume(id: SoundscapeChannelId, volume: number): void {
    const clamped = Math.max(0, Math.min(1, volume));
    this.volumes.set(id, clamped);

    if (clamped <= 0) {
      this.stopChannel(id);
      return;
    }

    const existing = this.activeNodes.get(id);
    if (existing && this.ctx) {
      const scale = id === "gamma40" || id === "alpha10" ? 0.28 : id === "rain" ? 1.15 : 1;
      existing.gainNode.gain.setTargetAtTime(clamped * scale, this.ctx.currentTime, 0.05);
    } else {
      this.startChannelNodes(id, clamped);
    }
  }

  public toggleChannel(id: SoundscapeChannelId): boolean {
    if (this.activeNodes.has(id)) {
      this.stopChannel(id);
      return false;
    }
    const vol = this.volumes.get(id) ?? 0.35;
    const targetVol = vol > 0 ? vol : 0.35;
    this.volumes.set(id, targetVol);
    this.startChannelNodes(id, targetVol);
    return true;
  }

  public stopChannel(id: SoundscapeChannelId): void {
    const active = this.activeNodes.get(id);
    if (active) {
      active.stop();
      this.activeNodes.delete(id);
    }
  }

  public getChannelState(id: SoundscapeChannelId): SoundscapeChannelState {
    return {
      active: this.activeNodes.has(id),
      volume: this.volumes.get(id) ?? 0.35,
    };
  }

  public getAllStates(): Record<SoundscapeChannelId, SoundscapeChannelState> {
    return {
      brown: this.getChannelState("brown"),
      pink: this.getChannelState("pink"),
      rain: this.getChannelState("rain"),
      gamma40: this.getChannelState("gamma40"),
      alpha10: this.getChannelState("alpha10"),
    };
  }

  public hasActiveChannels(): boolean {
    return this.activeNodes.size > 0;
  }

  public stopAll(): void {
    for (const id of Array.from(this.activeNodes.keys())) {
      this.stopChannel(id);
    }
    if (this.ctx) {
      const ctxToClose = this.ctx;
      this.ctx = null;
      this.masterGain = null;
      void ctxToClose.close().catch(() => {});
    }
  }
}

export const soundscapeMixer = new SoundscapeMixer();
