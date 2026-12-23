// Mirai's stand-in for node-pty (written by Mirai into the host bundle's node_modules; see node_pty_shim.rs).
// VS Code ships the native node-pty next to its extension host and some extensions (Gemini Code Assist) require it
// from `vscode.env.appRoot` when they load. This copy runs the program with plain pipes instead of a pseudo terminal:
// output and exit codes work, programs that need a real terminal (full-screen, raw keys) do not.
'use strict';

const childProcess = require('child_process');
const { EventEmitter } = require('events');

function disposable(emitter, event, listener) {
  emitter.on(event, listener);
  return { dispose: () => emitter.removeListener(event, listener) };
}

class PipeTerminal {
  constructor(file, args, options) {
    options = options || {};
    this._events = new EventEmitter();
    this.cols = options.cols || 80;
    this.rows = options.rows || 30;
    this.process = file;
    this.handleFlowControl = false;
    const argv = typeof args === 'string' ? [args] : Array.isArray(args) ? args : [];
    const env = Object.assign({}, options.env || process.env, { COLUMNS: String(this.cols), LINES: String(this.rows) });
    this._child = childProcess.spawn(file, argv, {
      cwd: options.cwd || process.cwd(),
      env,
      windowsHide: true,
      shell: false,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.pid = this._child.pid;
    const decode = (chunk) => (typeof chunk === 'string' ? chunk : chunk.toString(options.encoding || 'utf8'));
    const send = (chunk) => {
      const text = decode(chunk);
      this._events.emit('data', text);
    };
    this._child.stdout.on('data', send);
    this._child.stderr.on('data', send);
    let exited = false;
    const exit = (exitCode, signal) => {
      if (exited) return;
      exited = true;
      // Let the last output reach listeners before the exit.
      setImmediate(() => this._events.emit('exit', { exitCode: exitCode == null ? 1 : exitCode, signal: signal || undefined }));
    };
    this._child.on('error', (error) => {
      send(`${error && error.message ? error.message : String(error)}\r\n`);
      exit(1);
    });
    this._child.on('close', (code, signal) => exit(code, signal));
  }

  onData(listener) {
    return disposable(this._events, 'data', listener);
  }

  onExit(listener) {
    return disposable(this._events, 'exit', listener);
  }

  on(event, listener) {
    this._events.on(event, listener);
  }

  write(data) {
    if (this._child.stdin && !this._child.stdin.destroyed) {
      this._child.stdin.write(data);
    }
  }

  resize(cols, rows) {
    this.cols = cols;
    this.rows = rows;
  }

  clear() {}

  pause() {
    this._child.stdout.pause();
    this._child.stderr.pause();
  }

  resume() {
    this._child.stdout.resume();
    this._child.stderr.resume();
  }

  kill(signal) {
    try {
      this._child.kill(signal);
    } catch (_) {}
  }
}

function spawn(file, args, options) {
  return new PipeTerminal(file, args, options);
}

module.exports = { spawn, fork: spawn, createTerminal: spawn, open() { throw new Error('node-pty open() is not available in Mirai'); } };
