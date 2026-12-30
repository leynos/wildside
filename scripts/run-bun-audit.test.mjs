/** @file Tests the Bun audit wrapper that consumes the exception ledger. */

import { describe, expect, it, vi } from 'vitest';
import { buildBunAuditArgs, runBunAudit } from '../security/run-bun-audit.js';

describe('buildBunAuditArgs', () => {
  it('deduplicates and sorts ledger advisory ignores', () => {
    expect(
      buildBunAuditArgs([
        { advisory: 'GHSA-vghf-hv5q-vc2g' },
        { advisory: 'GHSA-48c2-rrv3-qjmp' },
        { advisory: 'GHSA-vghf-hv5q-vc2g' },
      ]),
    ).toEqual([
      'audit',
      '--ignore=GHSA-48c2-rrv3-qjmp',
      '--ignore=GHSA-vghf-hv5q-vc2g',
    ]);
  });
});

describe('runBunAudit', () => {
  it('passes ledger advisories to bun audit as explicit ignores', () => {
    const spawnSync = vi.fn(() => ({ status: 0, signal: null }));

    expect(
      runBunAudit(
        [
          {
            addedAt: '2026-06-28',
            advisory: 'GHSA-vghf-hv5q-vc2g',
            // Far-future expiry keeps the ledger non-expired regardless of the
            // run date, so this Bun-invocation assertion stays deterministic.
            // Expiry-policy behaviour is covered by the audit policy tests.
            expiresAt: '9999-12-31',
            id: 'TEST_EXCEPTION',
            package: 'validator',
            reason: 'Regression test fixture',
          },
        ],
        { spawnSync },
      ),
    ).toBe(0);

    expect(spawnSync).toHaveBeenCalledWith('bun', [
      'audit',
      '--ignore=GHSA-vghf-hv5q-vc2g',
    ], {
      encoding: 'utf8',
      stdio: ['ignore', 'pipe', 'pipe'],
      timeout: 30_000,
      killSignal: 'SIGKILL',
      maxBuffer: 8 * 1024 * 1024,
    });
  });

  it('throws when bun audit is signalled', () => {
    expect(() =>
      runBunAudit([], {
        spawnSync: () => ({ status: null, signal: 'SIGTERM' }),
      }),
    ).toThrow('bun audit was terminated by signal SIGTERM.');
  });

  it('returns the bun audit exit status when vulnerabilities are found', () => {
    expect(
      runBunAudit([], {
        spawnSync: () => ({ status: 1, signal: null }),
      }),
    ).toBe(1);
  });
});

describe('Bun audit transport failures', () => {
  const timeout = {
    status: 1,
    stdout: 'bun audit v1.2.21 (7c45ed97)\n',
    stderr: 'Timeout: audit request failed\n',
  };

  it.each([
    timeout,
    { ...timeout, stdout: '', stderr: '\x1b[31mTimeout\x1b[0m: audit request failed\n' },
    { status: null, error: { code: 'ETIMEDOUT' }, signal: 'SIGKILL' },
  ])('retries one isolated timeout with the same arguments', (failure) => {
    const spawnSync = vi.fn().mockReturnValueOnce(failure).mockReturnValueOnce({ status: 0 });
    const stderr = vi.fn();
    const stdout = vi.fn();

    expect(runBunAudit([], { spawnSync, stderr, stdout })).toBe(0);
    expect(spawnSync).toHaveBeenCalledTimes(2);
    expect(spawnSync.mock.calls[0]).toEqual(spawnSync.mock.calls[1]);
    expect(stderr).toHaveBeenCalledWith(expect.stringContaining('retrying once'));
  });

  it('fails closed as an infrastructure error after two timeouts', () => {
    const spawnSync = vi.fn(() => timeout);
    expect(() => runBunAudit([], { spawnSync, stderr: vi.fn(), stdout: vi.fn() }))
      .toThrow('infrastructure failure');
    expect(spawnSync).toHaveBeenCalledTimes(2);
  });

  it.each([
    { ...timeout, stdout: 'high severity finding\n' },
    { ...timeout, stderr: 'Timeout: audit request failed\n- GHSA-1234\n' },
    { ...timeout, status: 2 },
    { status: 1, stderr: 'ledger rejected\n' },
  ])('preserves non-transport failures and both output streams', (failure) => {
    const spawnSync = vi.fn(() => failure);
    const stderr = vi.fn();
    const stdout = vi.fn();
    expect(runBunAudit([], { spawnSync, stderr, stdout })).toBe(failure.status);
    expect(spawnSync).toHaveBeenCalledTimes(1);
    expect(stderr).toHaveBeenCalledWith(failure.stderr);
    if (failure.stdout) expect(stdout).toHaveBeenCalledWith(failure.stdout);
  });

  it.each(['ENOENT', 'ENOBUFS'])('propagates %s without retry', (code) => {
    const error = Object.assign(new Error(code), { code });
    const spawnSync = vi.fn(() => ({ error }));
    expect(() => runBunAudit([], { spawnSync })).toThrow(error);
    expect(spawnSync).toHaveBeenCalledTimes(1);
  });
});
