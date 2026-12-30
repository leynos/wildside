/**
 * @file Runtime schemas for `@app/types`.
 * Mirrors the TypeScript definitions to validate user data at runtime.
 */
import { z } from 'zod';

/** Runtime schema for a branded user identifier. */
export const UserIdSchema = z.guid().brand();
/** Runtime schema for a user record. */
export const UserSchema = z
  .object({
    id: UserIdSchema,
    // TODO(#types-casing): Remove when TS source switches to `displayName`.
    // snake/camel-case conversion is in place; property remains snake_case to mirror API payloads.
    display_name: z.string().trim().min(1, 'display_name must not be empty'),
  })
  .strict();
/** A single page follows the pagination crate’s maximum of 100 users. */
export const UsersSchema = z.array(UserSchema).max(100);

// Benign default: guards against accidental `import x from '@app/types'`.
// Always import named schemas from this module.
export default undefined;
