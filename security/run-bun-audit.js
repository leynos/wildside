#!/usr/bin/env node

/** @file Run `bun audit` with ignores sourced from the audit exception ledger. */

import { spawnSync } from 'node:child_process';
import { stripVTControlCharacters } from 'node:util';

import auditExceptions from './audit-exceptions.json' with { type: 'json' };
import { assertNoExpired } from './audit-exception-policy.js';
import { isExecutedDirectly } from '../scripts/direct-execution.mjs';

/**
 * Build the `bun audit` command arguments for the supplied exception ledger.
 *
 * @param {Array<{advisory: string}>} entries Audit exception entries.
 * @returns {string[]} Arguments for `bun`.
 * @example
 * buildBunAuditArgs([{ advisory: 'GHSA-vghf-hv5q-vc2g' }]);
 */
export function buildBunAuditArgs(entries) {
  const advisoryIds = [...new Set(entries.map((entry) => entry.advisory))].sort();
  return ['audit', ...advisoryIds.map((id) => `--ignore=${id}`)];
}

/**
 * Only retry a timeout with no other diagnostic on either stream. A finding
 * accompanying a timeout must survive even if a later request would succeed.
 * @example isAuditTimeout({ status: 1, stderr: 'Timeout: audit request failed' }); // true
 */
function isAuditTimeout(result) {
  const output = stripVTControlCharacters([result.stdout, result.stderr].join('\n'));
  const diagnostics = output.split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line && !/^bun audit v[\d.]+ \([a-f0-9]+\)$/.test(line));
  if (result.error) {
    return result.error.code === 'ETIMEDOUT' && diagnostics.length === 0;
  }
  return !result.signal && result.status === 1 && diagnostics.length === 1
    && diagnostics[0] === 'Timeout: audit request failed';
}

/**
 * Run Bun's audit command with ledger-backed advisory ignores.
 *
 * @param {Array<{advisory: string}>} entries Audit exception entries.
 * @param {{spawnSync: typeof spawnSync, stdout?: (text: string) => void, stderr?: (text: string) => void}} [auditIo] Process adapter.
 * @returns {number} Process exit status.
 * @example
 * runBunAudit([], { spawnSync: () => ({ status: 0, signal: null }) });
 */
export function runBunAudit(entries, auditIo = { spawnSync }) {
  assertNoExpired(entries);
  const stdout = auditIo.stdout ?? ((text) => process.stdout.write(text));
  const stderr = auditIo.stderr ?? ((text) => process.stderr.write(text));
  const args = buildBunAuditArgs(entries);

  for (let attempt = 1; attempt <= 2; attempt += 1) {
    const result = auditIo.spawnSync('bun', args, {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      timeout: 30_000,
      killSignal: 'SIGKILL',
      maxBuffer: 8 * 1024 * 1024,
    });
    if (result.stdout) stdout(result.stdout);
    if (result.stderr) stderr(result.stderr);
    if (isAuditTimeout(result)) {
      if (attempt === 1) stderr('bun audit timed out, retrying once.\n');
      continue;
    }
    if (result.error) throw result.error;
    if (result.signal) {
      throw new Error(`bun audit was terminated by signal ${result.signal}.`);
    }
    return result.status ?? 1;
  }
  throw new Error('bun audit infrastructure failure: timed out twice. No audit verdict.');
}

if (isExecutedDirectly(import.meta)) {
  try {
    process.exitCode = runBunAudit(auditExceptions);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
