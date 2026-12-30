/** @file Functional dry-run tests for the Makefile audit target contracts. */

import { execFile } from 'node:child_process';
import { mkdir, mkdtemp, readFile, rm, symlink, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { describe, expect, it } from 'vitest';

const execFileAsync = promisify(execFile);
const repositoryRoot = new URL('../', import.meta.url);

/**
 * Ask Make to print a target's execution plan without running the recipes.
 * @param {string} target Make target to dry-run.
 * @returns {Promise<string>} Commands Make would execute for the target.
 */
async function dryRunMake(target) {
  const { stdout } = await execFileAsync('make', ['--dry-run', '--always-make', target], {
    cwd: repositoryRoot,
  });
  return stdout;
}

describe('Makefile audit targets', () => {
  it('executes the aggregate audit target through node and Rust audits', async () => {
    const stdout = await dryRunMake('audit');

    expect(stdout).toContain('pnpm -r --if-present run audit');
    expect(stdout).toContain('pnpm run audit:validate');
    expect(stdout).toContain('pnpm run audit:bun');
    expect(stdout).toContain('cargo audit --file Cargo.lock');
  });

  it('does not reinstall node dependencies inside audit-node', async () => {
    const stdout = await dryRunMake('audit-node');

    expect(stdout).toContain('pnpm -r --if-present run audit');
    expect(stdout).toContain('pnpm run audit:validate');
    expect(stdout).toContain('pnpm run audit:bun');
    expect(stdout).not.toContain('pnpm -r install');
  });

  it('checks cargo-audit availability before running the Rust audit', async () => {
    const stdout = await dryRunMake('rust-audit');

    expect(stdout).toContain('command -v cargo-audit');
    expect(stdout).toContain('printf "Error: \'%s\' is required, but not installed\\n" "cargo-audit"');
    expect(stdout).toContain('cargo-audit@0.22.1');
  });

  it('passes every reviewed advisory as a separate ignore argument', async () => {
    const ledger = JSON.parse(
      await readFile(new URL('security/rust-audit-exceptions.json', repositoryRoot), 'utf8'),
    );
    const expected = ledger.flatMap(({ id }) => ['--ignore', id]);
    await expect(runRustAudit()).resolves.toEqual(['audit', '--file', 'Cargo.lock', ...expected]);
  });

  it('accepts a ledger without exceptions', async () => {
    await expect(runRustAudit([])).resolves.toEqual(['audit', '--file', 'Cargo.lock']);
  });

  const entry = {
    id: 'RUSTSEC-2000-0001',
    package: 'example',
    reason: 'Optional dependency disabled',
    removeWhen: 'Remove before enabling',
    addedAt: '2020-01-01',
    expiresAt: '2099-01-01',
  };

  it('derives ignores from the supplied ledger', async () => {
    await expect(runRustAudit([entry])).resolves.toEqual([
      'audit', '--file', 'Cargo.lock', '--ignore', entry.id,
    ]);
  });

  it.each([
    ['missing reason', { reason: undefined }],
    ['blank reason', { reason: '  ' }],
    ['missing condition', { removeWhen: undefined }],
    ['missing expiry', { expiresAt: undefined }],
    ['invalid date', { expiresAt: '2099-02-29' }],
    ['expired', { expiresAt: '2020-01-02' }],
    ['inverted dates', { addedAt: '2100-01-01' }],
    ['extra arguments', { id: 'RUSTSEC-2000-0002 --help' }],
    ['duplicate advisory', { id: entry.id }],
  ])('stops before invoking Cargo for %s', async (_label, change) => {
    await expect(runRustAudit([entry, { ...entry, id: 'RUSTSEC-2000-0002', ...change }]))
      .rejects.toMatchObject({ code: 2 });
  });
});

/**
 * Run the real recipe against a recording Cargo shim and optional test ledger.
 * @example await runRustAudit([]) // ['audit', '--file', 'Cargo.lock']
 */
async function runRustAudit(ledger) {
  const tempDir = await mkdtemp(join(tmpdir(), 'wildside-make-audit-'));
  const commandLog = join(tempDir, 'commands.log');
  const cargoPath = join(tempDir, 'cargo');
  const cargoAuditPath = join(tempDir, 'cargo-audit');
  const cargoAuditShim = '#!/usr/bin/env bash\nexit 0\n';
  const cargoShim = `#!/usr/bin/env bash
printf '%s\\n' "$@" >> "${commandLog}"
`;

  try {
    await writeFile(cargoAuditPath, cargoAuditShim, { mode: 0o755 });
    await writeFile(cargoPath, cargoShim, { mode: 0o755 });
    if (ledger) {
      const security = join(tempDir, 'security');
      await mkdir(security);
      await symlink(
        new URL('security/rust-audit-ignores.js', repositoryRoot),
        join(security, 'rust-audit-ignores.js'),
      );
      await writeFile(join(security, 'rust-audit-exceptions.json'), JSON.stringify(ledger));
    }
    const makefile = fileURLToPath(new URL('Makefile', repositoryRoot));
    await execFileAsync('make', ['-f', makefile, `CARGO=${cargoPath}`, 'rust-audit'], {
      cwd: ledger ? tempDir : repositoryRoot,
      env: {
        ...process.env,
        PATH: `${tempDir}:${process.env.PATH}`,
      },
    });
    return (await readFile(commandLog, 'utf8')).trimEnd().split('\n');
  } catch (error) {
    await expect(readFile(commandLog)).rejects.toMatchObject({ code: 'ENOENT' });
    throw error;
  } finally {
    await rm(tempDir, { force: true, recursive: true });
  }
}
