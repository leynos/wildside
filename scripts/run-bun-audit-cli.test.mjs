/** @file Check the Bun audit executable against a deterministic local process. */

import { spawnSync } from 'node:child_process';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, it } from 'vitest';

const bunShim = `#!/bin/sh
echo "called $*" >> calls
if [ -f attempted ]; then
  echo 'advisory reported' >&2
  exit 1
fi
: > attempted
echo 'bun audit v1.2.21 (7c45ed97)'
echo 'Timeout: audit request failed' >&2
exit 1
`;

it.each([
  { expiresAt: '2021-01-01', calls: 0, message: 'Audit exceptions have expired' },
  { expiresAt: '2099-01-01', calls: 2, message: 'advisory reported' },
])('fails closed with an exception expiring on $expiresAt', async ({ expiresAt, calls, message }) => {
  const cwd = await mkdtemp(join(tmpdir(), 'wildside-bun-audit-'));
  try {
    await cp(new URL('../security/', import.meta.url), join(cwd, 'security'), { recursive: true });
    await cp(
      new URL('./direct-execution.mjs', import.meta.url),
      join(cwd, 'scripts/direct-execution.mjs'),
    );
    await writeFile(join(cwd, 'package.json'), '{"type":"module"}');
    await writeFile(join(cwd, 'calls'), '');
    await writeFile(join(cwd, 'bun'), bunShim, { mode: 0o755 });
    const exception = {
      id: 'TEST',
      package: 'sample',
      advisory: 'GHSA-1111-2222-3333',
      addedAt: '2020-01-01',
      expiresAt,
    };
    await writeFile(join(cwd, 'security/audit-exceptions.json'), JSON.stringify([exception]));

    const result = spawnSync(process.execPath, ['security/run-bun-audit.js'], {
      cwd,
      env: { PATH: cwd },
      encoding: 'utf8',
      timeout: 4000,
    });
    if (result.error) throw result.error;
    expect(result.status).toBe(1);
    expect(result.stderr).toContain(message);
    const invocations = await readFile(join(cwd, 'calls'), 'utf8');
    expect(invocations.match(/^called .*$/gm) ?? []).toEqual(
      Array(calls).fill(`called audit --ignore=${exception.advisory}`),
    );
  } finally {
    await rm(cwd, { force: true, recursive: true });
  }
});
