import { createFileRoute, redirect } from "@tanstack/react-router";

// Image credits now close the open source notice, so old links land there.
export const Route = createFileRoute("/credits")({
  beforeLoad: () => {
    throw redirect({ to: "/legal/open-source", statusCode: 301 });
  },
});
