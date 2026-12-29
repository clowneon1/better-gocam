/** Reads the exact H.264 kind, such as "avc1.64002a", from the headers in front of a key picture. */
export function codecOf(d: Uint8Array): string | null {
  for (let i = 0; i + 6 < d.length; i++) {
    if (d[i] || d[i + 1] || d[i + 2] !== 1) continue;
    const kind = d[i + 3] & 31;
    if (kind === 7) return 'avc1.' + [d[i + 4], d[i + 5], d[i + 6]].map(b => b.toString(16).padStart(2, '0')).join('');
    if (kind === 5) return null; // the picture itself: no headers came first
  }
  return null;
}

type Make = (init: VideoDecoderInit) => VideoDecoder;
/** Plays the camera's video. It starts on the graphics card, and moves to the processor for good if that
 *  fails without ever showing a picture. Seen on a real HERO12 with an NVIDIA card: "Decoding error". */
export class Player {
  private decoder: VideoDecoder | null = null;
  private codec = '';
  private failed = false;
  private card = true;
  constructor(private show: (f: VideoFrame) => void, private make: Make = i => new VideoDecoder(i)) {}

  private get software() { return this.failed || !this.card; }
  /** Whether the graphics card may be used. Turning it on also gives a card that failed another try. */
  useCard(on: boolean) {
    if (on === this.card) return;
    this.card = on;
    this.failed = false;
    this.close(); // continues at the next key picture
  }

  push(key: boolean, time: number, data: Uint8Array) {
    if (key) {
      const now = codecOf(data) ?? this.codec;
      if (!now) return;
      if (!this.decoder) this.open();
      if (this.decoder!.state === 'unconfigured' || now !== this.codec)
        this.decoder!.configure({ codec: this.codec = now, optimizeForLatency: true, ...(this.software ? { hardwareAcceleration: 'prefer-software' as const } : {}) });
    }
    // A slow computer skips pictures rather than falling behind, and continues at the next key picture.
    if (this.decoder && this.decoder.decodeQueueSize > 8) return this.close();
    this.decoder?.decode(new EncodedVideoChunk({ type: key ? 'key' : 'delta', timestamp: time, data: data as BufferSource }));
  }
  close() { if (this.decoder && this.decoder.state !== 'closed') this.decoder.close(); this.decoder = null; }

  private open() {
    let shown = false;
    const mine = this.make({
      output: f => { shown = true; try { this.show(f); } finally { f.close(); } },
      // After a damaged picture the same decoder type is tried again.
      error: () => { if (!shown) this.failed = true; if (this.decoder === mine) this.decoder = null; },
    });
    this.decoder = mine;
  }
}
