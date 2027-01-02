/** @file User domain types shared between client and server.
 *  Invariants:
 *  - `id` is a branded string (`UserId`) parsed via `UserIdSchema`.
 *  - `displayName` is a trimmed, non-empty string.
 *  These schemas gate I/O at module boundaries to keep types and runtime in sync.
 */
import { z } from 'zod';

/** Runtime schema for a branded user identifier. */
export const UserIdSchema = z.guid().brand<'UserId'>();
/** Unique identifier for a user. */
export type UserId = z.infer<typeof UserIdSchema>;

/** Runtime schema for a user record. */
export const UserSchema = z
  .object({
    /** Branded unique identifier for the user. */
    id: UserIdSchema,
    /** Human-readable name; trimmed and guaranteed non-empty by the schema. */
    displayName: z.string().trim().min(1, 'displayName must not be empty'),
  })
  .strict();
/** User record returned from the API. */
export type User = z.infer<typeof UserSchema>;

/** A single page follows the pagination crate’s maximum of 100 users. */
export const UsersSchema = z.array(UserSchema).max(100);
/** Collection of user records. */
export type Users = z.infer<typeof UsersSchema>;
