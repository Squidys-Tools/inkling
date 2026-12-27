import type { DesktopBridge } from "inkling-library-core/desktop";
import { SegmentedControl } from "inkling-ui";
import * as stylex from "@stylexjs/stylex";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CardRow, inset, Section, settingsText } from "./parts.tsx";

const queryKey = ["rust-service"];
const options = [
  { value: "off", label: "Off" },
  { value: "on", label: "On" },
] as const;

/** Tries the library service being rewritten in Rust, in a copy of inkling that carries it. */
export function RustServiceSection({ service }: { service: DesktopBridge["rustService"] }) {
  const queryClient = useQueryClient();
  const { data: state } = useQuery({ queryKey, queryFn: () => service.state() });
  const change = useMutation({
    mutationFn: (enabled: boolean) => service.set(enabled),
    onSuccess: (next) => queryClient.setQueryData(queryKey, next),
    onError: () => queryClient.invalidateQueries({ queryKey }),
  });
  if (!state?.available) return null;
  const wentBack = change.isSuccess && change.variables && !state.enabled;
  const failed = change.isError || wentBack;
  const shown = change.isPending
    ? "Switching…"
    : change.isError
      ? "Couldn’t switch. Try again."
      : wentBack
        ? "It couldn’t open your library, so inkling went back to the usual one."
        : state.enabled
          ? "On. Your library runs on it now."
          : "Off";

  return (
    <Section label="Try early">
      <CardRow
        title="Rust background service"
        description="Runs your library on inkling’s new background program, which should use less memory. Your library stays the same, and you can switch back anytime."
        action={
          <SegmentedControl
            name="rust-service"
            control="rust-service"
            label="Rust background service"
            options={options}
            value={state.enabled ? "on" : "off"}
            disabled={change.isPending}
            onChange={(value) => change.mutate(value === "on")}
            style={[inset.capsule, inset.onCard, styles.segmented]}
          />
        }
      >
        <p role={failed ? "alert" : "status"} {...stylex.props(settingsText.status)}>
          {shown}
        </p>
      </CardRow>
    </Section>
  );
}

const styles = stylex.create({ segmented: { flexShrink: 0 } });
