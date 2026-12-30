/** @file Tests the shared audit helper, including the bulk advisory fallback. */

import { afterEach, beforeEach, describe, expect, it, mock } from 'bun:test';

const execFileSyncMock = mock();
const spawnSyncMock = mock();
const githubAdvisoryIdKey = 'github_advisory_id';
const packageNameKey = 'package_name';
let auditUtilsImportCounter = 0;

mock.module('node:child_process', () => ({
  execFileSync: execFileSyncMock,
  spawnSync: spawnSyncMock,
}));

const originalFetch = globalThis.fetch;

/**
 * Create a pnpm-like child-process result for audit command tests.
 * @param {{ status?: number | null, stdout?: string, error?: Error | undefined, signal?: string | null }} [options={}] Result overrides.
 * @param {number | null} [options.status=0] Process exit status.
 * @param {string} [options.stdout=''] Command stdout payload.
 * @param {Error | undefined} [options.error=undefined] Spawn error to surface.
 * @param {string | null} [options.signal=null] Signal that terminated the process.
 * @returns {{ error: Error | undefined, signal: string | null | undefined, status: number | null, stdout: string }} Mocked pnpm result object.
 * @example createPnpmResult({ status: 1, stdout: 'foo', error: new Error('boom'), signal: null }); // { error: Error('boom'), signal: null, status: 1, stdout: 'foo' }
 */
function createPnpmResult({ status = 0, stdout = '', error, signal } = {}) {
  return { error, signal, status, stdout };
}

/**
 * Configure the retired-endpoint pnpm audit flow for fallback tests.
 * @param {unknown[]} [lsPayload=[{ name: 'frontend-pwa', dependencies: {} }]] Parsed `pnpm ls` payload for the second mock result.
 * @returns {void}
 */
function setupRetiredPnpmAudit(lsPayload = [{ name: 'frontend-pwa', dependencies: {} }]) {
  spawnSyncMock
    .mockReturnValueOnce(
      createPnpmResult({
        status: 1,
        stdout: JSON.stringify({
          error: {
            code: 'ERR_PNPM_AUDIT_BAD_RESPONSE',
            message:
              'The audit endpoint responded with 410: {"error":"This endpoint is being retired. Use the bulk advisory endpoint instead."}',
          },
        }),
      }),
    )
    .mockReturnValueOnce(
      createPnpmResult({
        stdout: JSON.stringify(lsPayload),
      }),
    );
}

/**
 * Dynamically import the shared audit utility module under test.
 * @returns {Promise<typeof import('../../security/audit-utils.js')>} Imported audit utility module.
 */
async function loadAuditUtils() {
  const module = await import(`../../security/audit-utils.js?bun-test=${auditUtilsImportCounter}`);
  auditUtilsImportCounter += 1;
  return module;
}

describe('buildVersionMap', () => {
  it('rejects non-plain dependency tree objects', async () => {
    const { buildVersionMap } = await loadAuditUtils();

    expect(() => buildVersionMap(new Map())).toThrow(
      'pnpm ls returned an invalid dependency tree payload.',
    );
  });
});

describe('runAuditJson', () => {
  beforeEach(() => {
    execFileSyncMock.mockReset();
    spawnSyncMock.mockReset();
    globalThis.fetch = mock();
    // biome-ignore lint/style/noProcessEnv: tests simulate registry configuration.
    process.env.npm_config_registry = '';
    // biome-ignore lint/style/noProcessEnv: tests simulate registry configuration.
    process.env.NPM_CONFIG_REGISTRY = '';
  });

  afterEach(() => {
    globalThis.fetch = originalFetch;
    // biome-ignore lint/style/noProcessEnv: tests restore simulated registry configuration.
    delete process.env.npm_config_registry;
    // biome-ignore lint/style/noProcessEnv: tests restore simulated registry configuration.
    delete process.env.NPM_CONFIG_REGISTRY;
  });

  /**
   * Configure spawnSync mocks for the retired-endpoint fallback path.
   *
   * Delegates to {@link setupRetiredPnpmAudit} with a single `frontend-pwa` package entry,
   * optionally populated with the supplied dependency map.
   * @param {{ dependencies?: Record<string, unknown> }} [opts] Optional overrides.
   * @param {Record<string, unknown>} [opts.dependencies={}] Dependency map for the `pnpm ls` payload.
   * @returns {void}
   */
  function setupRetiredEndpointFallback({ dependencies = {} } = {}) {
    setupRetiredPnpmAudit([{ name: 'frontend-pwa', dependencies }]);
  }

  /**
   * Assert that spawnSync was invoked for the retired-endpoint fallback sequence.
   *
   * Verifies that `pnpm audit --json` was called first and `pnpm ls --json --depth Infinity`
   * was called second, both with `encoding: 'utf8'`.
   * @returns {void}
   */
  function assertFallbackSpawnCalls() {
    expect(spawnSyncMock).toHaveBeenNthCalledWith(
      1,
      'pnpm',
      ['audit', '--json'],
      expect.objectContaining({ encoding: 'utf8' }),
    );
    expect(spawnSyncMock).toHaveBeenNthCalledWith(
      2,
      'pnpm',
      ['ls', '--json', '--depth', 'Infinity'],
      expect.objectContaining({ encoding: 'utf8' }),
    );
  }

  it('returns pnpm audit output when the native command succeeds', async () => {
    spawnSyncMock.mockReturnValueOnce(
      createPnpmResult({
        status: 1,
        stdout: JSON.stringify({
          advisories: {
            validator: {
              [githubAdvisoryIdKey]: 'GHSA-vghf-hv5q-vc2g',
              title: 'Validator SSRF',
            },
          },
        }),
      }),
    );
    const { runAuditJson } = await loadAuditUtils();

    const result = await runAuditJson();

    expect(result).toEqual({
      json: {
        advisories: {
          validator: {
            [githubAdvisoryIdKey]: 'GHSA-vghf-hv5q-vc2g',
            title: 'Validator SSRF',
          },
        },
      },
      status: 1,
    });
    expect(fetch).not.toHaveBeenCalled();
    expect(execFileSyncMock).not.toHaveBeenCalled();
  });

  it.each([
    {
      command: 'audit',
      expectedError: 'pnpm audit was terminated by signal SIGTERM.',
      firstResult: createPnpmResult({ signal: 'SIGTERM' }),
    },
    {
      command: 'ls',
      expectedError: 'pnpm ls was terminated by signal SIGTERM.',
      firstResult: createPnpmResult({
        status: 1,
        stdout: JSON.stringify({
          error: {
            code: 'ERR_PNPM_AUDIT_BAD_RESPONSE',
            message:
              'The audit endpoint responded with 410: {"error":"This endpoint is being retired. Use the bulk advisory endpoint instead."}',
          },
        }),
      }),
      secondResult: createPnpmResult({ signal: 'SIGTERM' }),
    },
  ])('throws when pnpm $command is signalled', async ({
    expectedError,
    firstResult,
    secondResult,
  }) => {
    spawnSyncMock.mockReturnValueOnce(firstResult);
    if (secondResult) {
      spawnSyncMock.mockReturnValueOnce(secondResult);
    }
    const { runAuditJson } = await loadAuditUtils();

    await expect(runAuditJson()).rejects.toThrow(expectedError);
  });

  it('falls back to the bulk advisory endpoint when pnpm audit hits the retired endpoint', async () => {
    setupRetiredPnpmAudit([
      {
        name: 'frontend-pwa',
        path: '/tmp/frontend-pwa',
        dependencies: {
          '@app/types': {
            version: 'link:../packages/types',
          },
          validator: {
            version: '13.15.23',
            dependencies: {
              nanoid: {
                version: '3.3.11',
              },
            },
          },
        },
      },
    ]);
    execFileSyncMock.mockReturnValueOnce('https://registry.npmjs.org/\n');
    fetch.mockResolvedValueOnce({
      ok: true,
      status: 200,
      statusText: 'OK',
      text: async () =>
        JSON.stringify({
          validator: [
            {
              id: 100_000,
              url: 'https://github.com/advisories/GHSA-vghf-hv5q-vc2g',
              title: 'Validator SSRF',
              severity: 'high',
            },
          ],
          nanoid: [],
        }),
    });
    const { runAuditJson } = await loadAuditUtils();

    const result = await runAuditJson();

    assertFallbackSpawnCalls();
    expect(execFileSyncMock).toHaveBeenCalledWith(
      'pnpm',
      ['config', 'get', 'registry'],
      expect.objectContaining({ encoding: 'utf8' }),
    );
    expect(String(fetch.mock.calls[0][0])).toBe(
      'https://registry.npmjs.org/-/npm/v1/security/advisories/bulk',
    );
    expect(JSON.parse(fetch.mock.calls[0][1].body)).toEqual({
      nanoid: ['3.3.11'],
      validator: ['13.15.23'],
    });
    expect(result.json.advisories).toMatchSnapshot();
    expect(result).toEqual({
      json: {
        advisories: {
          'GHSA-vghf-hv5q-vc2g': {
            [githubAdvisoryIdKey]: 'GHSA-vghf-hv5q-vc2g',
            id: 100_000,
            [packageNameKey]: 'validator',
            severity: 'high',
            title: 'Validator SSRF',
            url: 'https://github.com/advisories/GHSA-vghf-hv5q-vc2g',
          },
        },
      },
      status: 1,
    });
  });

  it.each([
    {
      name: 'throws a clear error when the bulk advisory endpoint fails',
      fetchResponse: {
        ok: false,
        status: 503,
        statusText: 'Service Unavailable',
        text: async () => '{"error":"upstream unavailable"}',
      },
      expectedError: 'Bulk advisory audit failed (503 Service Unavailable)',
    },
    {
      name: 'rejects blank bulk advisory responses instead of treating them as empty JSON',
      fetchResponse: {
        ok: true,
        status: 200,
        statusText: 'OK',
        text: async () => '   ',
      },
      expectedError: 'Failed to parse bulk advisory audit JSON: response body was empty.',
    },
  ])('$name', async ({ fetchResponse, expectedError }) => {
    setupRetiredEndpointFallback();
    fetch.mockResolvedValueOnce(fetchResponse);
    const { runAuditJson } = await loadAuditUtils();

    await expect(runAuditJson()).rejects.toThrow(expectedError);
    expect(spawnSyncMock).toHaveBeenNthCalledWith(
      1,
      'pnpm',
      ['audit', '--json'],
      expect.objectContaining({ encoding: 'utf8' }),
    );
    expect(spawnSyncMock).toHaveBeenNthCalledWith(
      2,
      'pnpm',
      ['ls', '--json', '--depth', 'Infinity'],
      expect.objectContaining({ encoding: 'utf8' }),
    );
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(String(fetch.mock.calls[0][0])).toBe(
      'https://registry.npmjs.org/-/npm/v1/security/advisories/bulk',
    );
  });

  it('normalizes advisory IDs from the bulk payload URL to lowercase groups', async () => {
    setupRetiredEndpointFallback();
    fetch.mockResolvedValueOnce({
      ok: true,
      status: 200,
      statusText: 'OK',
      text: async () =>
        JSON.stringify({
          validator: [
            {
              id: 100_000,
              url: 'https://github.com/advisories/GHSA-Vghf-HV5Q-vC2G',
              title: 'Validator SSRF',
            },
          ],
        }),
    });
    const { runAuditJson } = await loadAuditUtils();

    const result = await runAuditJson();

    expect(result.json.advisories).toEqual({
      'GHSA-vghf-hv5q-vc2g': expect.objectContaining({
        [githubAdvisoryIdKey]: 'GHSA-vghf-hv5q-vc2g',
        [packageNameKey]: 'validator',
      }),
    });
    assertFallbackSpawnCalls();
    expect(fetch).toHaveBeenCalledTimes(1);
    expect(String(fetch.mock.calls[0][0])).toBe(
      'https://registry.npmjs.org/-/npm/v1/security/advisories/bulk',
    );
  });

  it('omits github advisory IDs when the bulk payload lacks a GHSA URL', async () => {
    setupRetiredEndpointFallback();
    fetch.mockResolvedValueOnce({
      ok: true,
      status: 200,
      statusText: 'OK',
      text: async () =>
        JSON.stringify({
          validator: [
            {
              id: 100_000,
              url: 'https://example.test/advisories/100000',
              title: 'Registry advisory',
            },
          ],
        }),
    });
    const { runAuditJson } = await loadAuditUtils();

    const result = await runAuditJson();

    expect(result.json.advisories).toEqual({
      'validator:100000': expect.objectContaining({
        id: 100_000,
        [packageNameKey]: 'validator',
        title: 'Registry advisory',
        url: 'https://example.test/advisories/100000',
      }),
    });
    expect(result.json.advisories['validator:100000']).not.toHaveProperty(githubAdvisoryIdKey);
    assertFallbackSpawnCalls();
  });
});
