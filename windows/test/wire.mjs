// WebSocket framing for the tests, on both sides.
import crypto from 'node:crypto';
export const accept = key => crypto.createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
export class Peer {
  constructor(socket, { masked = false, head = Buffer.alloc(0) } = {}) {
    Object.assign(this, { socket, masked, buf: head, onmessage: () => {}, closed: false });
    socket.on('data', d => { this.buf = Buffer.concat([this.buf, d]); this.read(); });
    socket.on('error', () => {});
    socket.on('close', () => { this.closed = true; this.onclose?.(); });
    setImmediate(() => this.read());
  }
  read() {
    for (;;) {
      const b = this.buf;
      if (b.length < 2) return;
      let len = b[1] & 127, at = 2;
      if (len === 126) { if (b.length < 4) return; len = b.readUInt16BE(2); at = 4; }
      else if (len === 127) { if (b.length < 10) return; len = Number(b.readBigUInt64BE(2)); at = 10; }
      const mask = b[1] & 128 ? b.subarray(at, at += 4) : null;
      if (b.length < at + len) return;
      const data = Buffer.from(b.subarray(at, at + len));
      if (mask) for (let i = 0; i < len; i++) data[i] ^= mask[i & 3];
      this.buf = b.subarray(at + len);
      const op = b[0] & 15;
      if (op === 9) this.write(data, 10); else if (op === 8) { this.onclosing?.(data); this.socket.end(); } else this.onmessage(data, op === 2);
    }
  }
  write(data, op) {
    data = Buffer.from(data);
    const n = data.length, bit = this.masked ? 128 : 0;
    const head = n < 126 ? Buffer.from([128 | op, bit | n]) : n < 65536 ? Buffer.from([128 | op, bit | 126, n >> 8, n & 255])
      : (() => { const h = Buffer.alloc(10); h[0] = 128 | op; h[1] = bit | 127; h.writeBigUInt64BE(BigInt(n), 2); return h; })();
    if (!this.masked) return void this.socket.write(Buffer.concat([head, data]));
    const mask = crypto.randomBytes(4);
    for (let i = 0; i < n; i++) data[i] ^= mask[i & 3];
    this.socket.write(Buffer.concat([head, mask, data]));
  }
}
