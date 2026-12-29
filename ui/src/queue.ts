/**
 * Runs camera actions one after another. The camera takes about a second to apply a change,
 * so a click made meanwhile must wait its turn, not get lost. Repeats of the newest waiting
 * or running action are ignored, so a double click does not record twice.
 */
export class Queue {
  private waiting: { key: string; job: () => Promise<void> }[] = [];
  private running = '';
  constructor(private changed: (busy: boolean) => void) {}
  add(key: string, job: () => Promise<void>) {
    if (key === (this.waiting.at(-1)?.key ?? this.running)) return;
    this.waiting.push({ key, job });
    if (!this.running) void this.drain();
  }
  private async drain() {
    for (let next = this.waiting.shift(); next; next = this.waiting.shift()) {
      this.running = next.key;
      this.changed(true);
      try { await next.job(); } catch { /* jobs report their own errors */ }
    }
    this.running = '';
    this.changed(false);
  }
}
