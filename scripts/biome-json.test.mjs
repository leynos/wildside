/** @file Exercise the workspace JSON assist without rewriting tracked files. */

import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { expect, test } from 'vitest';

const biome = createRequire(import.meta.url).resolve('@biomejs/biome/bin/biome');

test.each([
  ['frontend-pwa/example.json', ['key2', 'key10']],
  ['packages/types/package.json', ['key10', 'key2']],
  ['packages/tokens/src/tokens.json', ['key10', 'key2']],
])('the formatting pass respects key ordering for %s', (path, expected) => {
  const output = execFileSync(
    process.execPath,
    [biome, 'check', '--write', '--linter-enabled=false', `--stdin-file-path=${path}`],
    {
      input: '{"nested":{"key10":10,"key2":2}}',
      encoding: 'utf8',
      timeout: 10000,
    },
  );
  expect(Object.keys(JSON.parse(output).nested)).toEqual(expected);
});
