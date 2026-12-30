/** @file Exercise the validator executable with isolated audit and ledger inputs. */

import { spawnSync } from 'node:child_process';
import { cp, mkdtemp, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const ledgerEntry = {
  id: 'TEST',
  package: 'sample',
  advisory: 'GHSA-1111-2222-3333',
  reason: 'Controlled audit fixture',
  addedAt: '2025-01-01',
  expiresAt: '2099-01-01',
};
const finding = { github_advisory_id: ledgerEntry.advisory, title: 'Sample finding' };

/**
 * Copy the validator and its relative imports so concurrent runs never edit
 * the real ledger. Only the pnpm stand-in is on the child process search path.
 * @example const result = await validateLedger([]); // unexpected finding
 */
async function validateLedger(entries, advisory = finding, { unpatched = false } = {}) {
  const cwd = await mkdtemp(join(tmpdir(), 'wildside-validator-'));
  try {
    await cp(new URL('../security/', import.meta.url), join(cwd, 'security'), { recursive: true });
    if (unpatched) {
      // Keep the installed workspace and its dependency versions out of this failure case.
      await writeFile(
        join(cwd, 'security/validator-patch.js'),
        'export function isValidatorPatched() { return false; }',
      );
    }
    await symlink(fileURLToPath(new URL('../node_modules', import.meta.url)), join(cwd, 'node_modules'));
    await writeFile(join(cwd, 'package.json'), '{"type":"module"}');
    await writeFile(join(cwd, 'security/audit-exceptions.json'), JSON.stringify(entries));
    await writeFile(join(cwd, 'pnpm'), `#!/bin/sh
[ "$*" = "audit --json" ] || exit 2
printf '%s\\n' "$AUDIT_RESPONSE"
exit 1
`, { mode: 0o755 });
    const result = spawnSync(process.execPath, ['security/validate-audit.js'], {
      cwd,
      env: { PATH: cwd, AUDIT_RESPONSE: JSON.stringify({ advisories: { sample: advisory } }) },
      encoding: 'utf8',
      timeout: 4000,
    });
    if (result.error) throw result.error;
    return result;
  } finally {
    await rm(cwd, { force: true, recursive: true });
  }
}

describe('audit exception validator', () => {
  it('accepts a reported advisory covered by a valid exception', async () => {
    const { status, stdout, stderr } = await validateLedger([ledgerEntry]);
    expect(status, stderr).toBe(0);
    expect(stdout).toContain('vulnerabilities accounted for');
    expect(stderr).toBe('');
  });

  it('rejects a malformed ledger before reporting advisories', async () => {
    const { status, stderr } = await validateLedger({});
    expect(status).toBe(1);
    expect(stderr).toContain('Audit exceptions failed schema validation');
    expect(stderr).not.toContain(finding.title);
    expect(stderr).toMatchSnapshot();
  });

  it('fails and identifies an advisory missing from the ledger', async () => {
    const { status, stderr } = await validateLedger([]);
    expect(status).toBe(1);
    expect(stderr).toContain(finding.github_advisory_id);
    expect(stderr).toContain(finding.title);
    expect(stderr).toMatchSnapshot();
  });

  it('rejects a listed validator advisory when the patch is absent', async () => {
    const id = 'GHSA-vghf-hv5q-vc2g';
    const { status, stderr } = await validateLedger(
      [{ ...ledgerEntry, advisory: id, package: 'validator' }],
      { github_advisory_id: id },
      { unpatched: true },
    );
    expect(status).toBe(1);
    expect(stderr).toContain(`Validator vulnerability ${id}`);
    expect(stderr).toMatchSnapshot();
  });
});
