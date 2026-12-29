// Checks what the host provides beyond drawing (networking, WebSocket,
// images from a server, device APIs) from JavaScript: serves
// examples/sample-app/index.desktop-platform.js what it asks for, runs it in
// the shell headless, and exits non-zero unless every check passed.
//
//   node dev/platform-check.mjs [<the sample's packaged binary>]
//
// The binary is the sample's own, which has the native module one of the
// checks calls; by default, the one dev/build-desktop-macos.sh packaged.
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const app = path.join(root, 'examples/sample-app');
const shell = process.argv[2] ?? path.join(root, 'dist/macos/RNGpuDesktop.app/Contents/MacOS/RNGpuDesktop');
if (!fs.existsSync(shell)) {
  console.error(`${shell} does not exist. usage: node dev/platform-check.mjs [<the sample's packaged binary>]`);
  process.exit(2);
}

execFileSync(
  process.execPath,
  [path.join(root, 'package/js/bundle-metro.mjs'), '--root', app, '--entry', 'index.desktop-platform.js', '--out', 'platform'],
  { stdio: ['ignore', 'ignore', 'inherit'] },
);

const png = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAIAAADYYG7QAAAA70lEQVR42sXXsQ0CQRBD0S0MiUIISOiGGugC0RFIRNABXIQQ3O3Neuyx9GPrhTPtdn982p1ecNvLkVL7BmVMKhBsEoIwEw00bVFMTBDFRAblTXxQ0iQBZUwqEGwSgjCTFgSY5KBRUwVoyFQEipvqQEFTKShiqgatmgygvskD6phsoCWTEyQ1NfiqF5la5vVRmNr1sM80a3qeN3BZEN1EAHFNHBDRRANNWxQTE0QxkUF5Ex+UNElAGZMKBJuEIMykBQEmOWjUVAEaMhWB4qY6UNBUCoqYqkGrJgOob/KAOiYbaMnkBM2azKB/kx/0Y3oDCWrNNeS1Q34AAAAASUVORK5CYII=',
  'base64',
);

let results = null;
let pressed;
let answerLastImage = null;
const image = (response) => response.writeHead(200, { 'content-type': 'image/png' }).end(png);
const routes = {
  '/text': (_, response) => response.end('día 😀 日本'),
  '/bytes': (_, response) => response.end(Buffer.from([0, 1, 254, 255])),
  '/redirect': (_, response) => response.writeHead(302, { location: '/text' }).end(),
  '/set-cookie': (_, response) => response.writeHead(200, { 'set-cookie': 'seen=yes; Path=/' }).end(),
  '/slow': (_, response) => {
    response.write('one ');
    setTimeout(() => response.end('two'), 200);
  },
  '/never': () => {},
  '/image.png': (_, response) => image(response),
  '/loads.png': (_, response) => image(response),
  '/after-results.png': (_, response) => {
    answerLastImage = () => image(response);
  },
  // Only a request that carries the check's header gets the image.
  '/needs-header.png': (request, response) => {
    if (request.headers['x-platform-check'] === 'sent') image(response);
    else response.writeHead(403).end();
  },
  '/echo': (request, response, body) =>
    response.end(JSON.stringify({ method: request.method, url: request.url, headers: request.headers, body })),
  '/key': (_, response, body) => {
    pressed = body;
    response.end();
  },
  '/results': (_, response, body) => {
    results = JSON.parse(body);
    response.end();
    answerLastImage?.();
  },
};
const server = http.createServer((request, response) => {
  const chunks = [];
  request.on('data', (chunk) => chunks.push(chunk));
  request.on('end', () => {
    const route = routes[request.url.split('?')[0]];
    response.setHeader('x-served-by', 'platform-check');
    if (route) route(request, response, Buffer.concat(chunks).toString());
    else response.writeHead(404).end();
  });
});

// React Native's own dependency, so nothing to install for the check.
const { Server } = createRequire(path.join(app, 'package.json'))('ws');
const sockets = new Server({ noServer: true });
server.on('upgrade', (request, stream, head) => {
  if (request.url === '/not-a-socket') return stream.end('HTTP/1.1 403 Forbidden\r\n\r\n');
  sockets.handleUpgrade(request, stream, head, (socket) => {
    if (request.url === '/hang-up') return socket.close(4001, 'go away');
    // ws 7, which React Native uses, gives text as a string.
    socket.on('message', (data) => socket.send(data));
  });
});

await new Promise((resolve) => server.listen(18642, '127.0.0.1', resolve));
const out = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'platform-check-')), 'screen.png');
const run = spawn(path.resolve(shell), [path.join(app, 'dist-desktop/platform.hbc'), '--screenshot', out, '--size', '400x300', '--key', 'Shift+K', '--wait', '500', '--url', 'rngpu-sample://hello?from=check'], {
  stdio: ['ignore', 'inherit', 'inherit'],
});
const status = await new Promise((resolve) => run.on('exit', resolve));

results?.push({
  name: 'a key reaches the listeners of the app',
  error: pressed === '["K",true,false]' ? null : `got ${pressed}`,
});
for (const { name, error } of results ?? []) {
  console.log(`${error ? 'FAIL' : 'ok  '} ${name}${error ? `\n     ${error}` : ''}`);
}
const failed = results?.filter(({ error }) => error).length;
if (status !== 0 || results === null || failed > 0) {
  console.error(`platform check: FAILED (exit status ${status}, ${results ? `${failed} failed` : 'no results'})`);
  process.exit(1);
}
console.log(`platform check: ALL PASS (${results.length})`);
process.exit(0);
