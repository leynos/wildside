/** @file Functional dry-run tests for the Makefile audit target contracts. */

import { execFile } from 'node:child_process';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { describe, expect, it } from 'vitest';

const execFileAsync = promisify(execFile);
const repositoryRoot = new URL('../', import.meta.url);

/**
 * The exact cargo-audit invocation the Makefile must produce.
 *
 * Spelling every ignore out, rather than matching the command's prefix, is
 * what makes a dropped advisory suppression visible: a prefix match is
 * satisfied by the first ignore alone. Each entry is justified in the
 * Makefile's header comment and carries its own review date, so adding or
 * removing one is a deliberate edit here as well.
 */
const EXPECTED_CARGO_AUDIT =
  'cargo audit --file Cargo.lock --ignore RUSTSEC-2023-0071 --ignore RUSTSEC-2026-0258 --ignore RUSTSEC-2026-0459 --ignore RUSTSEC-2026-0594';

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
    expect(stdout).toContain(EXPECTED_CARGO_AUDIT);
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

  it('runs cargo audit against Cargo.lock with configured ignores', async () => {
    const stdout = await dryRunMake('rust-audit');

    expect(stdout).toContain(EXPECTED_CARGO_AUDIT);
  });

  it('executes rust-audit after checking cargo-audit availability', async () => {
    const tempDir = await mkdtemp(join(tmpdir(), 'wildside-make-audit-'));
    const commandLogDir = await mkdtemp(join(tmpdir(), 'wildside-audit-log-'));
    const commandLog = join(commandLogDir, 'commands.log');
    const cargoPath = join(tempDir, 'cargo');
    const cargoAuditPath = join(tempDir, 'cargo-audit');
    const cargoAuditShim = '#!/usr/bin/env bash\nexit 0\n';
    const cargoShim = `#!/usr/bin/env bash
printf 'cargo %s\\n' "$*" >> "${commandLog}"
`;

    await writeFile(cargoAuditPath, cargoAuditShim, { mode: 0o755 });
    await writeFile(cargoPath, cargoShim, { mode: 0o755 });

    try {
      await execFileAsync('make', [`CARGO=${cargoPath}`, 'rust-audit'], {
        cwd: repositoryRoot,
        env: {
          ...process.env,
          PATH: `${tempDir}:${process.env.PATH}`,
        },
      });

      await expect(readFile(commandLog, 'utf8')).resolves.toBe(
        `${EXPECTED_CARGO_AUDIT}\n`,
      );
    } finally {
      await rm(tempDir, { force: true, recursive: true });
      await rm(commandLogDir, { force: true, recursive: true });
    }
  });
});

describe('audit-node execution', () => {
  it.each([0, 7])('propagates the validator result (exit %i)', async (exitCode) => {
    const cwd = await mkdtemp(join(tmpdir(), 'wildside-node-audit-'));
    const log = join(cwd, 'commands');
    try {
      await writeFile(join(cwd, 'pnpm'), `#!/bin/sh
printf '%s\\n' "$*" >> "$COMMAND_LOG"
if [ "$*" = "run audit:validate" ]; then exit "$VALIDATOR_EXIT"; fi
`, { mode: 0o755 });
      // Skip dependency installation, leaving the actual audit recipe intact.
      const args = ['--old-file=deps', `PATH=${cwd}:/usr/bin:/bin`, 'audit-node'];
      const run = execFileAsync('make', args, {
        cwd: repositoryRoot,
        timeout: 4000,
        env: {
          ...process.env,
          COMMAND_LOG: log,
          VALIDATOR_EXIT: String(exitCode),
        },
      });
      if (exitCode === 0) await run;
      else await expect(run).rejects.toMatchObject({ code: 2 });
      const calls = (await readFile(log, 'utf8')).trim().split('\n');
      expect(calls).toEqual([
        '-r --if-present run audit',
        'run audit:validate',
        ...(exitCode === 0 ? ['run audit:bun'] : []),
      ]);
    } finally {
      await rm(cwd, { force: true, recursive: true });
    }
  });
});
