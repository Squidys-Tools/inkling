import type { SpaceKind } from "inkling-library-core";

/**
 * What a Space is called on screen: a Regular Space is a Pile, filled by hand, and a Smart Space is
 * a Trail, which follows its search as new things are saved. The code and stored data keep "Space".
 */
export const kindName = (kind: SpaceKind) => (kind === "smart" ? "Trail" : "Pile");
