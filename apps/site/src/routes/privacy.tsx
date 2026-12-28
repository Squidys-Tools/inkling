import { createFileRoute, redirect } from "@tanstack/react-router";

// The privacy page moved into the legal library; old links land on the full policy.
export const Route = createFileRoute("/privacy")({
  beforeLoad: () => {
    throw redirect({ to: "/legal/privacy", statusCode: 301 });
  },
});
