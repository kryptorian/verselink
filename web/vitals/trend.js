// Estimates how fast a 0..1 value is changing from recent samples (least-squares slope).
const WINDOW_S = 180;
const MIN_SPAN_S = 15;
const STEADY_PER_S = 0.00002; // below ~0.12 %/min counts as steady

export class TrendEstimator {
  constructor() {
    this.samples = [];
  }

  /** Adds a sample (value 0..1, time in seconds) and returns the current estimate. */
  add(value, t) {
    const last = this.samples[this.samples.length - 1];
    // Eating, drinking or healing makes the value jump up: start measuring again from there.
    if (last && value - last.v > 0.03) this.samples = [];
    if (!last || t - last.t >= 1 || !this.samples.length) this.samples.push({ t, v: value });
    while (this.samples.length && t - this.samples[0].t > WINDOW_S) this.samples.shift();
    return this.estimate(value);
  }

  estimate(current) {
    const s = this.samples;
    if (s.length < 3 || s[s.length - 1].t - s[0].t < MIN_SPAN_S) return { state: "learning" };
    const n = s.length;
    const mt = s.reduce((a, x) => a + x.t, 0) / n;
    const mv = s.reduce((a, x) => a + x.v, 0) / n;
    let num = 0, den = 0;
    for (const x of s) { num += (x.t - mt) * (x.v - mv); den += (x.t - mt) ** 2; }
    const slope = den > 0 ? num / den : 0; // per second
    if (slope < -STEADY_PER_S) return { state: "falling", ratePerMin: -slope * 60, secondsToEmpty: current / -slope };
    if (slope > STEADY_PER_S) return { state: "rising", ratePerMin: slope * 60 };
    return { state: "steady" };
  }
}
