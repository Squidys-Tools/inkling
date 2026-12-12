// The one switch between the shipped canvas engine and the baked films.
// Only a build with `VITE_MASCOT_BAKE=1` flips it; nothing else reads the flag.
export const BAKED_MASCOT: boolean = (import.meta as { env?: Record<string, string> }).env
  ? (import.meta as { env: Record<string, string> }).env.VITE_MASCOT_BAKE === "1"
  : false;
