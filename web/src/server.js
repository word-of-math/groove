/* Talking to the server. It sends what's on, and sends it again whenever that changes. */

export class Server {
  constructor(hear) {
    this.hear = hear;
    this.busy = new Map();
    document.addEventListener('visibilitychange', () => { if (!document.hidden) { this.listen(); } });
    window.addEventListener('online', () => { this.listen(); });
    this.listen();
  }

  // A phone drops the line while the app is in the background, so call again every time it's back.
  listen() {
    if (this.line) { this.line.close(); }
    this.line = new EventSource('/api/events');
    this.line.onmessage = (event) => { this.hear({ online: true, ...JSON.parse(event.data) }); };
    this.line.onerror = () => {
      this.hear({ online: false });
      if (this.line.readyState === EventSource.CLOSED) { setTimeout(() => { this.listen(); }, 2000); }
    };
  }

  // Ask for something. A refusal comes back as { message, hint, fix }.
  async send(method, path, body) {
    const text = typeof body === 'string';
    let answer;
    try {
      answer = await fetch(`/api/${path}`, { method, headers: body === undefined ? {} : { 'content-type': text ? 'text/plain' : 'application/json' }, body: text ? body : JSON.stringify(body) });
    } catch (problem) {
      throw { message: 'The server doesn’t answer.', hint: 'It may be restarting. Trying again in a moment usually helps.' };
    }
    const said = await answer.json().catch(() => { return {}; });
    if (!answer.ok) { throw said.message ? said : { message: 'The server couldn’t do that.', hint: '' }; }
    return said;
  }

  // Wait until nothing about this is on its way anymore.
  async settled(key) {
    while (this.busy.has(key)) { await new Promise((done) => { setTimeout(done, 30); }); }
  }

  // For sliders and typing: while one request is on its way, only the newest one waits.
  async stream(key, method, path, body) {
    const next = { method, path, body };
    if (this.busy.has(key)) { this.busy.get(key).next = next; return; }
    const line = { next };
    this.busy.set(key, line);
    try {
      while (line.next) {
        const { method: how, path: where, body: what } = line.next;
        line.next = null;
        await this.send(how, where, what);
      }
    } finally {
      this.busy.delete(key);
    }
  }
}
