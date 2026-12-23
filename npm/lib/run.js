// Runs a Barro binary with the arguments and the streams of this process.

'use strict';

const { spawn } = require('node:child_process');
const { ensure } = require('./binary.js');

module.exports = async function run(tool) {
  let file;
  try {
    file = await ensure(tool);
  } catch (error) {
    process.stderr.write(`${error.expected ? error.message : error.stack}\n`);
    process.exit(1);
  }
  const child = spawn(file, process.argv.slice(2), { stdio: 'inherit' });
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
    process.on(signal, () => child.kill(signal));
  }
  child.on('error', (error) => {
    process.stderr.write(`barro: could not start ${file}: ${error.message}\n`);
    process.exit(1);
  });
  child.on('exit', (code, signal) => {
    if (signal) process.kill(process.pid, signal);
    else process.exit(code ?? 1);
  });
};
