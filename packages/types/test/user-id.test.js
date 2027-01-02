/** @file Which identifiers `UserIdSchema` accepts. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { z } from 'zod';
import { UserIdSchema } from '../index.js';

test('UserIdSchema accepts a GUID', () => {
  assert.equal(UserIdSchema.safeParse('3fa85f64-5717-4562-b3fc-2c963f66afa6').success, true);
});

test('UserIdSchema rejects a string that is not a GUID', () => {
  assert.equal(UserIdSchema.safeParse('not-a-uuid').success, false);
});

test('UserIdSchema accepts any 8-4-4-4-12 hex GUID, including ones that are not RFC UUIDs', () => {
  const guid = '11111111-1111-1111-1111-111111111111';

  assert.equal(z.uuid().safeParse(guid).success, false);
  assert.equal(UserIdSchema.safeParse(guid).success, true);
});
