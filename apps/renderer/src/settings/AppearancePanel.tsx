import * as stylex from "@stylexjs/stylex";
import { SegmentedControl } from "@inkling/ui";
import { chrome } from "../desktop.ts";
import { setAppearance, useAppearance } from "./appearance.ts";
import { appearanceOptions } from "./appearanceModel.ts";
import { Advanced, CardRow, inset, Panel, PanelBody, Section } from "./parts.tsx";

export function AppearancePanel({ onClose }: { onClose: () => void }) {
  const { sidebar, gridColumns, windowControlsAtRest } = useAppearance();
  const capsule = [inset.capsule, inset.onCard, styles.segmented];
  return (
    <Panel title="Appearance" note="How the library and the window look." onClose={onClose}>
      <PanelBody>
        <Section label="Library">
          <CardRow
            title="Grid columns"
            description="How many cards sit side by side. They grow and shrink with the window."
            action={
              <SegmentedControl
                name="appearance-grid-columns"
                control="appearance-grid-columns"
                label="Grid columns"
                options={appearanceOptions.gridColumns}
                value={gridColumns}
                onChange={(value) => setAppearance("gridColumns", value)}
                style={capsule}
              />
            }
          />
        </Section>
        <Advanced control="appearance-advanced">
          <CardRow
            title="Space pictures"
            description="Show each Space in the sidebar by its newest picture, or by its four newest."
            action={
              <SegmentedControl
                name="appearance-sidebar"
                control="appearance-sidebar"
                label="Space pictures"
                options={appearanceOptions.sidebar}
                value={sidebar}
                onChange={(value) => setAppearance("sidebar", value)}
                style={capsule}
              />
            }
          />
          {chrome.controls === "custom-right" && (
            <CardRow
              title="Window buttons"
              description="Minimize, maximize and close. Show them when the pointer reaches the corner, or always."
              action={
                <SegmentedControl
                  name="appearance-window-controls-at-rest"
                  control="appearance-window-controls-at-rest"
                  label="Window buttons"
                  options={appearanceOptions.windowControlsAtRest}
                  value={windowControlsAtRest}
                  onChange={(value) => setAppearance("windowControlsAtRest", value)}
                  style={capsule}
                />
              }
            />
          )}
        </Advanced>
      </PanelBody>
    </Panel>
  );
}

const styles = stylex.create({
  segmented: { flexShrink: 0 },
});
