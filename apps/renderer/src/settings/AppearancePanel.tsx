import * as stylex from "@stylexjs/stylex";
import { SegmentedControl } from "@inkling/ui";
import { chrome } from "../desktop.ts";
import { setAppearance, useAppearance } from "./appearance.ts";
import { appearanceOptions } from "./appearanceModel.ts";
import { Advanced, CardRow, inset, Panel, PanelBody, Section } from "./parts.tsx";

export function AppearancePanel({ onClose }: { onClose: () => void }) {
  const { theme, contrast, sidebar, cardSize, windowControlsAtRest } = useAppearance();
  const capsule = [inset.capsule, inset.onCard, styles.segmented];
  return (
    <Panel title="Appearance" note="How the library and the window look." onClose={onClose}>
      <PanelBody>
        <Section label="Theme">
          <CardRow
            title="Theme"
            description="System follows your computer's light or dark setting as it changes."
            action={
              <SegmentedControl
                name="appearance-theme"
                control="appearance-theme"
                label="Theme"
                options={appearanceOptions.theme}
                value={theme}
                onChange={(value) => setAppearance("theme", value)}
                style={capsule}
              />
            }
          />
          <CardRow
            title="Contrast"
            description="High draws text, edges and focus rings darker on light and brighter on dark."
            action={
              <SegmentedControl
                name="appearance-contrast"
                control="appearance-contrast"
                label="Contrast"
                options={appearanceOptions.contrast}
                value={contrast}
                onChange={(value) => setAppearance("contrast", value)}
                style={capsule}
              />
            }
          />
        </Section>
        <Section label="Library">
          <CardRow
            title="Sidebar"
            description="Cover shows each Pile and Trail by its newest item. Strip shows its four newest."
            action={
              <SegmentedControl
                name="appearance-sidebar"
                control="appearance-sidebar"
                label="Sidebar style"
                options={appearanceOptions.sidebar}
                value={sidebar}
                onChange={(value) => setAppearance("sidebar", value)}
                style={capsule}
              />
            }
          />
          <CardRow
            title="Card size"
            description="Each row holds as many cards of this size as the window fits."
            action={
              <SegmentedControl
                name="appearance-card-size"
                control="appearance-card-size"
                label="Card size"
                options={appearanceOptions.cardSize}
                value={cardSize}
                onChange={(value) => setAppearance("cardSize", value)}
                style={capsule}
              />
            }
          />
          <CardRow
            title="Pile and Trail pictures"
            description="Show each Pile and Trail in the sidebar by its newest picture, or by its four newest."
            action={
              <SegmentedControl
                name="appearance-sidebar"
                control="appearance-sidebar"
                label="Pile and Trail pictures"
                options={appearanceOptions.sidebar}
                value={sidebar}
                onChange={(value) => setAppearance("sidebar", value)}
                style={capsule}
              />
            }
          />
        </Section>
        {chrome.controls === "custom-right" && (
          <Advanced control="appearance-advanced">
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
          </Advanced>
        )}
      </PanelBody>
    </Panel>
  );
}

const styles = stylex.create({
  segmented: { flexShrink: 0 },
});
