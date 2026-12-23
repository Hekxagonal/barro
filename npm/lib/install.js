// After install: fetch both binaries now, so that the first start of the MCP
// server does not wait for a download. A failure here is not fatal: the
// launchers try again when they run.

'use strict';

const { ensure } = require('./binary.js');

(async () => {
  if (process.env.BARRO_BINARY_DIR) return;
  for (const tool of ['barro-mcp', 'barro']) {
    try {
      await ensure(tool);
    } catch (error) {
      process.stderr.write(`${error.expected ? error.message : error.stack}\nbarro: it will be tried again on the first run\n`);
      return;
    }
  }
})();
