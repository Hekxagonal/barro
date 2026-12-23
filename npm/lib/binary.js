// Finds the Barro binary for this machine, downloading it from the GitHub
// release of this version the first time. Everything said to the person goes
// to standard error: standard output belongs to the MCP protocol.

'use strict';

const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const { version } = require('../package.json');

// A mirror may be given; what it serves is still checked against the checksums of the package.
const RELEASES = process.env.BARRO_RELEASES_URL || 'https://github.com/Hekxagonal/barro/releases/download';
const TARGETS = {
  'win32-x64': 'x86_64-pc-windows-msvc',
  'linux-x64': 'x86_64-unknown-linux-gnu',
  'darwin-arm64': 'aarch64-apple-darwin',
  'darwin-x64': 'x86_64-apple-darwin',
};

function fail(message) {
  const error = new Error(message);
  error.expected = true;
  return error;
}

// The name of the release asset for `tool` ("barro" or "barro-mcp") here.
function asset(tool) {
  const target = TARGETS[`${process.platform}-${process.arch}`];
  if (!target) {
    throw fail(
      `barro: no prebuilt binary for ${process.platform} ${process.arch}\n` +
        '  fix: build it from source with `cargo install --git https://github.com/Hekxagonal/barro barro-mcp barro-cli`\n' +
        '       and point BARRO_BINARY_DIR at the folder with the binaries',
    );
  }
  return `${tool}-${target}${process.platform === 'win32' ? '.exe' : ''}`;
}

// Checksums of the assets of this version, written into the package when it is published.
function checksums() {
  try {
    return require('./checksums.json');
  } catch {
    throw fail(
      'barro: this copy of the package has no checksums, so nothing can be downloaded safely\n' +
        '  fix: install a published version, or set BARRO_BINARY_DIR to a folder with binaries you built',
    );
  }
}

async function download(name, to) {
  const expected = checksums()[name];
  if (!expected) throw fail(`barro: version ${version} has no binary called ${name}`);
  const url = `${RELEASES}/v${version}/${name}`;
  process.stderr.write(`barro: downloading ${name} ${version}...\n`);
  let response;
  try {
    response = await fetch(url, { redirect: 'follow' });
  } catch (error) {
    throw fail(`barro: could not reach ${url} (${error.cause?.code ?? error.message})\n  fix: check the connection and run it again`);
  }
  if (!response.ok) throw fail(`barro: ${url} answered ${response.status}\n  fix: check that release v${version} exists`);
  const bytes = Buffer.from(await response.arrayBuffer());
  const got = crypto.createHash('sha256').update(bytes).digest('hex');
  if (got !== expected) {
    throw fail(`barro: ${name} does not match its checksum (got ${got}, expected ${expected}); nothing was installed`);
  }
  fs.mkdirSync(path.dirname(to), { recursive: true });
  // Written beside its place and renamed, so that a stopped download leaves nothing that looks whole.
  const partial = `${to}.${process.pid}.part`;
  fs.writeFileSync(partial, bytes, { mode: 0o755 });
  fs.renameSync(partial, to);
}

// The path of the binary of `tool`, fetched first when it is not there yet.
async function ensure(tool) {
  const local = process.env.BARRO_BINARY_DIR;
  if (local) {
    const file = path.join(local, tool + (process.platform === 'win32' ? '.exe' : ''));
    if (!fs.existsSync(file)) throw fail(`barro: BARRO_BINARY_DIR is set but ${file} does not exist`);
    return file;
  }
  const name = asset(tool);
  const file = path.join(__dirname, '..', 'vendor', version, name);
  if (!fs.existsSync(file)) await download(name, file);
  return file;
}

module.exports = { ensure };
