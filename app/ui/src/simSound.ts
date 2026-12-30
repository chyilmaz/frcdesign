/** Sounds of the simulation. Everything is made here from simple waves, so there are no sound files. */
import type { SimRobot, SimState } from "./types";

type Voice = { gain: GainNode; tones: OscillatorNode[] };

export class SimSound {
  private context: AudioContext | null = null;
  private out!: GainNode;
  private noise!: AudioBuffer;
  private voices: { drive: Voice; shooter: Voice; intake: Voice } | null = null;
  private level = 0;
  private old: SimState | null = null;
  /** Newest event that was heard */
  private heard = 0;
  private hit = 0;

  constructor() {
    // The browsers allow sound only after the person did something
    addEventListener("pointerdown", this.wake);
    addEventListener("keydown", this.wake);
  }

  close() {
    removeEventListener("pointerdown", this.wake);
    removeEventListener("keydown", this.wake);
    void this.context?.close();
    this.context = null;
  }

  /** 0 is silent and 1 is loud */
  set volume(v: number) {
    this.level = v;
    if (this.context) this.out.gain.setTargetAtTime(v * v, this.context.currentTime, 0.03);
  }

  private wake = () => {
    if (!this.level) return;
    if (!this.context) this.open();
    if (this.context?.state === "suspended") void this.context.resume();
  };

  private open() {
    if (typeof AudioContext === "undefined") return;
    const c = (this.context = new AudioContext({ latencyHint: "interactive" }));
    const press = c.createDynamicsCompressor();
    this.out = c.createGain();
    this.out.gain.value = this.level ** 2;
    this.out.connect(press).connect(c.destination);
    this.noise = c.createBuffer(1, c.sampleRate, c.sampleRate);
    const data = this.noise.getChannelData(0);
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1;
    const voice = (types: OscillatorType[], low: number): Voice => {
      const [gain, filter] = [c.createGain(), c.createBiquadFilter()];
      gain.gain.value = 0;
      filter.type = "lowpass";
      filter.frequency.value = low;
      filter.connect(gain).connect(this.out);
      const tones = types.map((type) => {
        const o = c.createOscillator();
        o.type = type;
        o.connect(filter);
        o.start();
        return o;
      });
      return { gain, tones };
    };
    this.voices = { drive: voice(["sawtooth", "triangle"], 900), shooter: voice(["triangle", "sine"], 2600), intake: voice(["square"], 500) };
  }

  private hum(v: Voice, loud: number, pitches: number[]) {
    const now = this.context!.currentTime;
    v.gain.gain.setTargetAtTime(loud, now, 0.05);
    pitches.forEach((p, i) => v.tones[i]!.frequency.setTargetAtTime(p, now, 0.04));
  }

  /** A short tone that slides from one pitch to the other */
  private tone(from: number, to: number, seconds: number, loud: number, type: OscillatorType = "sine", wait = 0) {
    const c = this.context!;
    const at = c.currentTime + wait;
    const [o, g] = [c.createOscillator(), c.createGain()];
    o.type = type;
    o.frequency.setValueAtTime(from, at);
    o.frequency.exponentialRampToValueAtTime(to, at + seconds);
    g.gain.setValueAtTime(0.0001, at);
    g.gain.exponentialRampToValueAtTime(loud, at + 0.008);
    g.gain.exponentialRampToValueAtTime(0.0001, at + seconds);
    o.connect(g).connect(this.out);
    o.start(at);
    o.stop(at + seconds + 0.02);
  }

  /** Air: noise around one pitch */
  private puff(pitch: number, seconds: number, loud: number) {
    const c = this.context!;
    const [s, f, g] = [c.createBufferSource(), c.createBiquadFilter(), c.createGain()];
    s.buffer = this.noise;
    f.type = "bandpass";
    f.frequency.setValueAtTime(pitch, c.currentTime);
    f.frequency.exponentialRampToValueAtTime(pitch * 0.4, c.currentTime + seconds);
    g.gain.setValueAtTime(loud, c.currentTime);
    g.gain.exponentialRampToValueAtTime(0.0001, c.currentTime + seconds);
    s.connect(f).connect(g).connect(this.out);
    s.start(0, Math.random() * 0.5, seconds);
  }

  private horn(notes: [pitch: number, at: number, seconds: number][]) {
    for (const [pitch, at, seconds] of notes) for (const k of [1, 1.5]) this.tone(pitch * k, pitch * k * 0.995, seconds, 0.16, "sawtooth", at);
  }

  /** Motors become quiet: the simulation stands */
  still() {
    if (this.context && this.voices) for (const v of Object.values(this.voices)) this.hum(v, 0, []);
  }

  /** Forgets the old start */
  reset() {
    this.old = null;
    this.heard = 0;
    this.still();
  }

  /** Called for each new state of the core */
  hear(s: SimState, robot: SimRobot) {
    const old = this.old;
    this.old = s;
    const fresh = (s.events ?? []).filter((e) => e.t > this.heard);
    this.heard = Math.max(this.heard, ...fresh.map((e) => e.t));
    if (!this.context || !this.voices || !this.level || this.context.state !== "running") return;
    const of = (role: string) => Math.max(0, ...robot.mechanisms.map((m, i) => (m.role === role ? Math.abs(s.mechanisms[i]?.speed ?? 0) : 0)));
    const pace = Math.max(s.speed, Math.abs(s.spin) * 0.3, ...s.wheels.map((w) => Math.abs(w.speed)));
    this.hum(this.voices.drive, Math.min(0.11, 0.035 * pace + 0.0004 * Math.abs(s.drive_a)) * +(pace > 0.03), [70 + 95 * pace, 141 + 192 * pace]);
    const wheel = of("shooter");
    this.hum(this.voices.shooter, Math.min(0.09, wheel * 0.0003), [90 + wheel * 1.6, 183 + wheel * 3.2]);
    const roller = of("intake");
    this.hum(this.voices.intake, Math.min(0.045, roller * 0.0006), [45 + Math.min(260, roller * 0.9)]);
    // Many at one time sound like one
    const names = new Set(fresh.map((e) => e.name));
    if (names.has("shot")) (this.puff(1500, 0.16, 0.5), this.tone(240, 80, 0.13, 0.4));
    if (names.has("take")) this.tone(320, 520, 0.07, 0.2, "triangle");
    if (names.has("score")) (this.tone(880, 880, 0.12, 0.15), this.tone(1318, 1318, 0.22, 0.15, "sine", 0.07));
    if (names.has("hook")) this.tone(1400, 700, 0.08, 0.2, "square");
    if (names.has("climb")) [523, 659, 784].forEach((p, i) => this.tone(p, p, 0.2, 0.15, "triangle", i * 0.1));
    if (names.has("brownout")) this.tone(200, 70, 0.4, 0.3, "sawtooth");
    // A sudden stop is a hit against something
    const lost = old && s.t > old.t ? Math.hypot(s.velocity[0] - old.velocity[0], s.velocity[1] - old.velocity[1]) : 0;
    if (old && lost > 0.55 && lost / (s.t - old.t) > 25 && s.t > this.hit + 0.3) ((this.hit = s.t), this.puff(260, 0.2, Math.min(1, lost * 0.5)), this.tone(110, 45, 0.18, Math.min(0.6, lost * 0.3)));
    if (s.phase && old?.phase && s.phase.name !== old.phase.name) this.horn([[330, 0, 0.35]]);
    if (s.phase && s.t > 0 && !(old && old.t > 0)) this.horn([[392, 0, 0.18], [523, 0.2, 0.45]]);
    if (s.over && old && !old.over) this.horn([[220, 0, 1.1]]);
  }
}
