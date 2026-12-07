import type { ControlId } from "@inkling/contracts/controls";

declare module "react" {
  interface HTMLAttributes<T> {
    /** The id programs click or select this by; register it in `@inkling/contracts/controls`. */
    "data-control"?: ControlId;
  }
}
