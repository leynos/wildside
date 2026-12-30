/** @file User domain types shared between client and server.
 *  Invariants:
 *  - `id` is a branded string (`UserId`) parsed via `UserIdSchema`.
 *  - `displayName` is a trimmed, non-empty string.
 *  These schemas gate I/O at module boundaries to keep types and runtime in sync.
 */
import { z } from 'zod';
/** Runtime schema for a branded user identifier. */
export declare const UserIdSchema: z.core.$ZodBranded<z.ZodGUID, "UserId", "out">;
/** Unique identifier for a user. */
export type UserId = z.infer<typeof UserIdSchema>;
/** Runtime schema for a user record. */
export declare const UserSchema: z.ZodObject<{
    id: z.core.$ZodBranded<z.ZodGUID, "UserId", "out">;
    displayName: z.ZodString;
}, z.core.$strict>;
/** User record returned from the API. */
export type User = z.infer<typeof UserSchema>;
/** A single page follows the pagination crate’s maximum of 100 users. */
export declare const UsersSchema: z.ZodArray<z.ZodObject<{
    id: z.core.$ZodBranded<z.ZodGUID, "UserId", "out">;
    displayName: z.ZodString;
}, z.core.$strict>>;
/** Collection of user records. */
export type Users = z.infer<typeof UsersSchema>;
