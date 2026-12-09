// 100% Procedural DMCA-Safe Web Audio Soundscape for Silt & Seal Broadcast Mode
// Pure Web Audio API synthesis — zero external audio files, safe for Twitch/OBS streaming.

function normalizeSeasonKey(raw) {
  const s = String(raw || "dry").toLowerCase().replace(/[\s_-]+/g, "");
  if (s.includes("spore") || s.includes("rain")) return "spore_rains";
  if (s.includes("alkali") || s.includes("wind")) return "alkali_wind";
  if (s.includes("static") || s.includes("cold")) return "static_cold";
  return "dry";
}

export class BroadcastAudio {
  constructor() {
    this.ctx = null;
    this.masterGain = null;
    this.compressor = null;
    this.noiseBuffer = null;

    this.enabled = false;
    this.pendingAutoEnable = false;
    this.season = "dry";
    this.masterVolume = 0.72;

    // Ambient nodes
    this.ambientGroup = null;
    this.rainDropTimer = null;

    // Rate-limiting map: sfxKey -> lastPlayedMs
    this.cooldowns = new Map();
    this.lastAnySfxMs = 0;
  }

  isEnabled() {
    return this.enabled;
  }

  _ensureContext() {
    if (this.ctx) return true;
    const AudioCtx = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtx) return false;

    this.ctx = new AudioCtx();
    this.compressor = this.ctx.createDynamicsCompressor();
    this.compressor.threshold.value = -16;
    this.compressor.knee.value = 18;
    this.compressor.ratio.value = 4;
    this.compressor.attack.value = 0.006;
    this.compressor.release.value = 0.18;

    this.masterGain = this.ctx.createGain();
    this.masterGain.gain.value = 0.0001;

    this.masterGain.connect(this.compressor);
    this.compressor.connect(this.ctx.destination);

    this.noiseBuffer = this._createPinkBrownNoiseBuffer(4.0);
    return true;
  }

  _createPinkBrownNoiseBuffer(seconds) {
    const sr = this.ctx.sampleRate;
    const length = Math.floor(sr * seconds);
    const buffer = this.ctx.createBuffer(2, length, sr);
    for (let ch = 0; ch < 2; ch++) {
      const data = buffer.getChannelData(ch);
      let b0 = 0;
      let b1 = 0;
      let b2 = 0;
      let brown = 0;
      for (let i = 0; i < length; i++) {
        const white = Math.random() * 2 - 1;
        // Blend soft pink + warm brown noise
        b0 = 0.99765 * b0 + white * 0.099046;
        b1 = 0.96300 * b1 + white * 0.2965164;
        b2 = 0.57000 * b2 + white * 1.0526913;
        const pink = (b0 + b1 + b2 + white * 0.1848) * 0.09;
        brown = (brown + 0.02 * white) / 1.02;
        data[i] = Math.max(-1, Math.min(1, pink * 0.65 + brown * 1.65));
      }
      // Smooth loop crossfade at edges (0.15s)
      const fadeLen = Math.min(Math.floor(sr * 0.15), Math.floor(length / 4));
      for (let i = 0; i < fadeLen; i++) {
        const t = i / fadeLen;
        data[length - fadeLen + i] = data[length - fadeLen + i] * (1 - t) + data[i] * t;
      }
    }
    return buffer;
  }

  async enable() {
    if (!this._ensureContext()) return false;
    try {
      if (this.ctx.state === "suspended") {
        await this.ctx.resume();
      }
    } catch {
      // Browser blocked autoplay until user gesture
      this.pendingAutoEnable = true;
      return false;
    }

    if (this.ctx.state !== "running") {
      this.pendingAutoEnable = true;
      return false;
    }

    this.pendingAutoEnable = false;
    this.enabled = true;

    const now = this.ctx.currentTime;
    this.masterGain.gain.cancelScheduledValues(now);
    this.masterGain.gain.setValueAtTime(Math.max(0.0001, this.masterGain.gain.value), now);
    this.masterGain.gain.linearRampToValueAtTime(this.masterVolume, now + 0.45);

    this._startAmbient(this.season);
    return true;
  }

  disable() {
    this.enabled = false;
    this.pendingAutoEnable = false;
    this._stopRainDrops();
    if (this.ctx && this.masterGain) {
      const now = this.ctx.currentTime;
      this.masterGain.gain.cancelScheduledValues(now);
      this.masterGain.gain.setValueAtTime(this.masterGain.gain.value, now);
      this.masterGain.gain.linearRampToValueAtTime(0.0001, now + 0.25);
    }
    setTimeout(() => {
      if (!this.enabled) this._teardownAmbient();
    }, 320);
  }

  async toggle() {
    if (this.enabled) {
      this.disable();
      return false;
    }
    return this.enable();
  }

  armAutoEnableOnGesture() {
    this.pendingAutoEnable = true;
    const unlock = async () => {
      if (!this.pendingAutoEnable) return;
      const ok = await this.enable();
      if (ok) {
        window.removeEventListener("pointerdown", unlock);
        window.removeEventListener("keydown", unlock);
      }
    };
    window.addEventListener("pointerdown", unlock, { passive: true });
    window.addEventListener("keydown", unlock, { passive: true });
    // Also attempt immediately (works in OBS Browser Source with autoplay allowed)
    this.enable().catch(() => {});
  }

  setSeason(rawSeason) {
    const next = normalizeSeasonKey(rawSeason);
    if (next === this.season && this.ambientGroup) return;
    this.season = next;
    if (this.enabled && this.ctx && this.ctx.state === "running") {
      this._startAmbient(next);
    }
  }

  _stopRainDrops() {
    if (this.rainDropTimer) {
      clearInterval(this.rainDropTimer);
      this.rainDropTimer = null;
    }
  }

  _teardownAmbient() {
    this._stopRainDrops();
    if (!this.ambientGroup) return;
    const old = this.ambientGroup;
    this.ambientGroup = null;
    try {
      const now = this.ctx ? this.ctx.currentTime : 0;
      if (old.gain) {
        old.gain.gain.cancelScheduledValues(now);
        old.gain.gain.setValueAtTime(old.gain.gain.value, now);
        old.gain.gain.linearRampToValueAtTime(0.0001, now + 0.8);
      }
      setTimeout(() => {
        for (const node of old.stoppables || []) {
          try { node.stop(); } catch {}
          try { node.disconnect(); } catch {}
        }
        try { old.gain?.disconnect(); } catch {}
      }, 950);
    } catch {
      // Ignore cleanup errors
    }
  }

  _startAmbient(seasonKey) {
    this._teardownAmbient();
    if (!this.ctx || !this.masterGain || !this.noiseBuffer) return;

    const now = this.ctx.currentTime;
    const bedGain = this.ctx.createGain();
    bedGain.gain.setValueAtTime(0.0001, now);
    bedGain.connect(this.masterGain);

    const stoppables = [];

    // Continuous shaped noise bed
    const noise = this.ctx.createBufferSource();
    noise.buffer = this.noiseBuffer;
    noise.loop = true;

    const filter = this.ctx.createBiquadFilter();
    const lfo = this.ctx.createOscillator();
    const lfoGain = this.ctx.createGain();

    if (seasonKey === "spore_rains") {
      // Soft rain patter bed
      filter.type = "bandpass";
      filter.frequency.value = 1150;
      filter.Q.value = 0.55;
      lfo.frequency.value = 0.18;
      lfoGain.gain.value = 180;
      bedGain.gain.linearRampToValueAtTime(0.045, now + 1.4);

      // Gentle occasional droplet clicks
      this.rainDropTimer = setInterval(() => {
        if (!this.enabled || !this.ctx || this.ctx.state !== "running") return;
        if (Math.random() > 0.55) return;
        this._playRainDroplet();
      }, 420);
    } else if (seasonKey === "alkali_wind") {
      // Whistling desert wind
      filter.type = "bandpass";
      filter.frequency.value = 540;
      filter.Q.value = 3.1;
      lfo.frequency.value = 0.11;
      lfoGain.gain.value = 230;
      bedGain.gain.linearRampToValueAtTime(0.042, now + 1.4);
    } else if (seasonKey === "static_cold") {
      // Crisp crystalline sub-hum + icy air shimmer
      filter.type = "highpass";
      filter.frequency.value = 1400;
      filter.Q.value = 0.7;
      lfo.frequency.value = 0.09;
      lfoGain.gain.value = 320;
      bedGain.gain.linearRampToValueAtTime(0.032, now + 1.4);

      const drone1 = this.ctx.createOscillator();
      const drone2 = this.ctx.createOscillator();
      const droneGain = this.ctx.createGain();
      drone1.type = "sine";
      drone1.frequency.value = 73.42; // D2
      drone2.type = "triangle";
      drone2.frequency.value = 220.0; // A3
      droneGain.gain.value = 0.18;
      const droneFilt = this.ctx.createBiquadFilter();
      droneFilt.type = "lowpass";
      droneFilt.frequency.value = 360;
      drone1.connect(droneFilt);
      drone2.connect(droneFilt);
      droneFilt.connect(droneGain);
      droneGain.connect(bedGain);
      drone1.start(now);
      drone2.start(now);
      stoppables.push(drone1, drone2);
    } else {
      // Dry: warm gentle breeze + soft harmonic warmth
      filter.type = "lowpass";
      filter.frequency.value = 360;
      filter.Q.value = 0.9;
      lfo.frequency.value = 0.14;
      lfoGain.gain.value = 105;
      bedGain.gain.linearRampToValueAtTime(0.044, now + 1.4);

      const warmPad = this.ctx.createOscillator();
      const padGain = this.ctx.createGain();
      warmPad.type = "sine";
      warmPad.frequency.value = 110.0;
      padGain.gain.value = 0.09;
      warmPad.connect(padGain);
      padGain.connect(bedGain);
      warmPad.start(now);
      stoppables.push(warmPad);
    }

    lfo.connect(lfoGain);
    lfoGain.connect(filter.frequency);
    noise.connect(filter);
    filter.connect(bedGain);

    noise.start(now);
    lfo.start(now);
    stoppables.push(noise, lfo);

    this.ambientGroup = { gain: bedGain, stoppables };
  }

  _playRainDroplet() {
    const now = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const g = this.ctx.createGain();
    const base = 900 + Math.random() * 1400;
    osc.type = "sine";
    osc.frequency.setValueAtTime(base, now);
    osc.frequency.exponentialRampToValueAtTime(base * 1.45, now + 0.045);
    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(0.009, now + 0.006);
    g.gain.exponentialRampToValueAtTime(0.0001, now + 0.075);
    osc.connect(g);
    g.connect(this.masterGain);
    osc.start(now);
    osc.stop(now + 0.085);
  }

  _canPlaySfx(key, cooldownMs = 3500) {
    if (!this.enabled || !this.ctx || this.ctx.state !== "running") return false;
    const nowMs = performance.now();
    if (nowMs - this.lastAnySfxMs < 550) return false;
    const prev = this.cooldowns.get(key) || 0;
    if (nowMs - prev < cooldownMs) return false;
    this.cooldowns.set(key, nowMs);
    this.lastAnySfxMs = nowMs;
    return true;
  }

  // Crisp low TV-broadcast news stinger chime
  playBreakingStinger() {
    if (!this._canPlaySfx("breaking", 6000)) return;
    const now = this.ctx.currentTime;

    // Subtle sub thump
    const sub = this.ctx.createOscillator();
    const subG = this.ctx.createGain();
    sub.type = "sine";
    sub.frequency.setValueAtTime(118, now);
    sub.frequency.exponentialRampToValueAtTime(52, now + 0.28);
    subG.gain.setValueAtTime(0.0001, now);
    subG.gain.linearRampToValueAtTime(0.14, now + 0.015);
    subG.gain.exponentialRampToValueAtTime(0.0001, now + 0.34);
    sub.connect(subG);
    subG.connect(this.masterGain);
    sub.start(now);
    sub.stop(now + 0.36);

    // 3-note news chord (D4 -> A4 -> E5)
    const notes = [293.66, 440.0, 659.25];
    notes.forEach((freq, idx) => {
      const t = now + idx * 0.075;
      const osc = this.ctx.createOscillator();
      const mod = this.ctx.createOscillator();
      const modG = this.ctx.createGain();
      const g = this.ctx.createGain();

      osc.type = "triangle";
      osc.frequency.setValueAtTime(freq, t);
      mod.type = "sine";
      mod.frequency.setValueAtTime(freq * 2.0, t);
      modG.gain.setValueAtTime(freq * 0.35, t);
      modG.gain.exponentialRampToValueAtTime(1.0, t + 0.45);

      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(0.065, t + 0.012);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.85);

      mod.connect(modG);
      modG.connect(osc.frequency);
      osc.connect(g);
      g.connect(this.masterGain);

      osc.start(t);
      mod.start(t);
      osc.stop(t + 0.9);
      mod.stop(t + 0.9);
    });
  }

  // Resonant warm FM bronze bell on blueprint discovery
  playTechGong() {
    if (!this._canPlaySfx("tech", 5500)) return;
    const now = this.ctx.currentTime;
    const freqs = [220.0, 329.63];
    freqs.forEach((carrierFreq, idx) => {
      const t = now + idx * 0.05;
      const carrier = this.ctx.createOscillator();
      const mod = this.ctx.createOscillator();
      const modGain = this.ctx.createGain();
      const g = this.ctx.createGain();

      carrier.type = "sine";
      carrier.frequency.setValueAtTime(carrierFreq, t);
      mod.type = "sine";
      mod.frequency.setValueAtTime(carrierFreq * 1.414, t);

      modGain.gain.setValueAtTime(carrierFreq * 1.15, t);
      modGain.gain.exponentialRampToValueAtTime(4.0, t + 1.8);

      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(idx === 0 ? 0.095 : 0.055, t + 0.018);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 2.3);

      mod.connect(modGain);
      modGain.connect(carrier.frequency);
      carrier.connect(g);
      g.connect(this.masterGain);

      carrier.start(t);
      mod.start(t);
      carrier.stop(t + 2.4);
      mod.stop(t + 2.4);
    });
  }

  // Deep brassy sawtooth+filter horn on siege or militia clash
  playWarHorn() {
    if (!this._canPlaySfx("war", 7000)) return;
    const now = this.ctx.currentTime;
    const filt = this.ctx.createBiquadFilter();
    filt.type = "lowpass";
    filt.frequency.setValueAtTime(160, now);
    filt.frequency.linearRampToValueAtTime(520, now + 0.35);
    filt.frequency.exponentialRampToValueAtTime(190, now + 1.45);
    filt.Q.value = 2.4;

    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(0.09, now + 0.22);
    g.gain.setValueAtTime(0.085, now + 0.85);
    g.gain.exponentialRampToValueAtTime(0.0001, now + 1.55);

    filt.connect(g);
    g.connect(this.masterGain);

    // Detuned brass fifth (D2 + D2 detuned + A2)
    const pitches = [73.42, 74.05, 110.0];
    pitches.forEach((p, idx) => {
      const osc = this.ctx.createOscillator();
      osc.type = "sawtooth";
      osc.frequency.setValueAtTime(p * 0.97, now);
      osc.frequency.linearRampToValueAtTime(p, now + 0.18);
      osc.frequency.setValueAtTime(p, now + 1.1);
      osc.frequency.linearRampToValueAtTime(p * 0.96, now + 1.5);
      const voiceG = this.ctx.createGain();
      voiceG.gain.value = idx === 2 ? 0.38 : 0.45;
      osc.connect(voiceG);
      voiceG.connect(filt);
      osc.start(now);
      osc.stop(now + 1.6);
    });
  }

  // Bright metallic coin/bell chime on convoy or bullion arrival
  playTradeBell() {
    if (!this._canPlaySfx("trade", 4500)) return;
    const now = this.ctx.currentTime;
    const chime = [1046.5, 1318.5, 1568.0];
    chime.forEach((f, idx) => {
      const t = now + idx * 0.055;
      const osc = this.ctx.createOscillator();
      const g = this.ctx.createGain();
      osc.type = "sine";
      osc.frequency.setValueAtTime(f, t);
      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(0.042, t + 0.006);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.55);
      osc.connect(g);
      g.connect(this.masterGain);
      osc.start(t);
      osc.stop(t + 0.6);
    });
  }

  // Subtle metallic anvil clink when zooming onto workshops/forges
  playForgeClink() {
    if (!this._canPlaySfx("forge", 5000)) return;
    const now = this.ctx.currentTime;
    const freqs = [1340, 2145, 3190];
    freqs.forEach((f, i) => {
      const osc = this.ctx.createOscillator();
      const g = this.ctx.createGain();
      osc.type = "triangle";
      osc.frequency.setValueAtTime(f, now);
      g.gain.setValueAtTime(0.0001, now);
      g.gain.linearRampToValueAtTime(0.032 / (i + 1), now + 0.003);
      g.gain.exponentialRampToValueAtTime(0.0001, now + 0.24 - i * 0.04);
      osc.connect(g);
      g.connect(this.masterGain);
      osc.start(now);
      osc.stop(now + 0.28);
    });
  }

  // Subtle industrial electrical hum when focusing power grids / brownouts
  playDynamoHum(isBrownout = false) {
    if (!this._canPlaySfx("dynamo", 5500)) return;
    const now = this.ctx.currentTime;
    const osc = this.ctx.createOscillator();
    const osc2 = this.ctx.createOscillator();
    const filt = this.ctx.createBiquadFilter();
    const g = this.ctx.createGain();

    osc.type = "sawtooth";
    osc.frequency.setValueAtTime(isBrownout ? 54 : 60, now);
    osc2.type = "triangle";
    osc2.frequency.setValueAtTime(isBrownout ? 109 : 120, now);

    filt.type = "bandpass";
    filt.frequency.setValueAtTime(isBrownout ? 240 : 320, now);
    filt.Q.value = 3.0;

    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(0.045, now + 0.12);
    if (isBrownout) {
      g.gain.setValueAtTime(0.015, now + 0.25);
      g.gain.setValueAtTime(0.045, now + 0.34);
    }
    g.gain.exponentialRampToValueAtTime(0.0001, now + 0.72);

    osc.connect(filt);
    osc2.connect(filt);
    filt.connect(g);
    g.connect(this.masterGain);

    osc.start(now);
    osc2.start(now);
    osc.stop(now + 0.76);
    osc2.stop(now + 0.76);
  }

  // Soft crisp quill scratch tick on diplomatic courier dispatch
  playQuillScratch() {
    if (!this._canPlaySfx("quill", 3500)) return;
    if (!this.noiseBuffer) return;
    const now = this.ctx.currentTime;
    [0, 0.065].forEach((offset, idx) => {
      const t = now + offset;
      const src = this.ctx.createBufferSource();
      src.buffer = this.noiseBuffer;
      const filt = this.ctx.createBiquadFilter();
      filt.type = "bandpass";
      filt.frequency.setValueAtTime(idx === 0 ? 2900 : 3400, t);
      filt.Q.value = 2.6;
      const g = this.ctx.createGain();
      g.gain.setValueAtTime(0.0001, t);
      g.gain.linearRampToValueAtTime(0.055, t + 0.008);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.048);
      src.connect(filt);
      filt.connect(g);
      g.connect(this.masterGain);
      src.start(t, Math.random() * 2.0, 0.06);
    });
  }

  // Subtle airy camera cut whoosh
  playFocusWhoosh() {
    if (!this._canPlaySfx("whoosh", 3500)) return;
    if (!this.noiseBuffer) return;
    const now = this.ctx.currentTime;
    const src = this.ctx.createBufferSource();
    src.buffer = this.noiseBuffer;
    const filt = this.ctx.createBiquadFilter();
    filt.type = "bandpass";
    filt.frequency.setValueAtTime(220, now);
    filt.frequency.exponentialRampToValueAtTime(780, now + 0.16);
    filt.frequency.exponentialRampToValueAtTime(260, now + 0.36);
    filt.Q.value = 1.6;
    const g = this.ctx.createGain();
    g.gain.setValueAtTime(0.0001, now);
    g.gain.linearRampToValueAtTime(0.036, now + 0.12);
    g.gain.exponentialRampToValueAtTime(0.0001, now + 0.38);
    src.connect(filt);
    filt.connect(g);
    g.connect(this.masterGain);
    src.start(now, Math.random() * 2.0, 0.42);
  }
}
