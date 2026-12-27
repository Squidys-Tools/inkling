import type { ControlId } from "inkling-ui/controls";
import { ChevronRightIcon, Icon, XIcon, type IconComponent } from "inkling-ui/icons";
import { Button } from "inkling-ui";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, radius, space, text } from "inkling-ui/tokens.stylex";
import { type ComponentProps, type ReactNode, useId, useState } from "react";
import { ScrollArea } from "../reader/ScrollArea.tsx";
import { actionLooks, flow, flowLabels, flowTones, inset, settingsText, styles } from "./settingsPartsStyles.ts";

/** One settings section: a header with the close button, then a scrolling body. */
export function Panel({
  title,
  note,
  before,
  tools,
  onClose,
  children,
}: {
  title: string;
  note?: ReactNode;
  before?: ReactNode;
  tools?: ReactNode;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <section aria-labelledby="settings-panel-title" {...stylex.props(styles.panel)}>
      <header {...stylex.props(styles.header)}>
        <div {...stylex.props(styles.heading)}>
          {before}
          <h2 id="settings-panel-title" {...stylex.props(styles.title)}>
            {title}
          </h2>
          {note && <p {...stylex.props(styles.note)}>{note}</p>}
        </div>
        <div {...stylex.props(styles.tools)}>
          {tools}
          <button
            type="button"
            aria-label="Close settings"
            data-control="close-settings"
            onClick={onClose}
            {...stylex.props(styles.close)}
          >
            <Icon icon={XIcon} size={16} strokeWidth={1.25} />
          </button>
        </div>
      </header>
      {children}
    </section>
  );
}

export function PanelBody({ children }: { children: ReactNode }) {
  return (
    <ScrollArea style={styles.body} viewportStyle={styles.bodyViewport}>
      <div {...stylex.props(styles.bodyContent)}>{children}</div>
    </ScrollArea>
  );
}

/** Stands in for a section that needs the desktop app. */
export function EmptyState({
  icon,
  title,
  children,
}: {
  icon: IconComponent;
  title: string;
  children: ReactNode;
}) {
  return (
    <div {...stylex.props(styles.empty)}>
      <div aria-hidden="true" {...stylex.props(styles.emptyIcon)}>
        <Icon icon={icon} size={19} />
      </div>
      <h3 {...stylex.props(styles.emptyTitle)}>{title}</h3>
      <p {...stylex.props(styles.emptyText)}>{children}</p>
    </div>
  );
}

/**
 * A labeled group of settings on one card, like the details panel's Details. `bare` leaves the
 * card out, for controls that are each a box of their own.
 */
export function Section({
  label,
  bare,
  children,
}: {
  label: string;
  bare?: boolean;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section aria-labelledby={id} {...stylex.props(styles.section)}>
      <h3 id={id} {...stylex.props(styles.sectionLabel)}>
        {label}
      </h3>
      {bare ? children : <Card>{children}</Card>}
    </section>
  );
}

/**
 * Settings few people need, folded under one disclosure at the end of a panel. Closed, its
 * contents are out of a program's reach too, so the summary carries a control id to open it.
 */
export function Advanced({ control, children }: { control: ControlId; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <details
      onToggle={(event) => setOpen(event.currentTarget.open)}
      {...stylex.props(styles.section)}
    >
      <summary data-control={control} {...stylex.props(styles.sectionLabel, styles.advanced)}>
        <span
          aria-hidden="true"
          {...stylex.props(styles.advancedIcon, open && styles.advancedOpen)}
        >
          <Icon icon={ChevronRightIcon} size={12} />
        </span>
        Advanced
      </summary>
      <Card>{children}</Card>
    </details>
  );
}

export function Card({ children }: { children: ReactNode }) {
  return <div {...stylex.props(styles.card)}>{children}</div>;
}

/** One setting on a Section's card: its name and what it does, then its control. */
export function CardRow({
  title,
  description,
  action,
  children,
}: {
  title: string;
  description?: ReactNode;
  action?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div {...stylex.props(styles.cardRow)}>
      <div {...stylex.props(styles.rowText)}>
        <h4 {...stylex.props(styles.cardRowTitle)}>{title}</h4>
        {description && <p {...stylex.props(styles.cardRowDescription)}>{description}</p>}
        {children}
      </div>
      {action}
    </div>
  );
}

type ActionButtonProps = Omit<ComponentProps<typeof Button>, "variant" | "style" | "icon"> & {
  icon?: IconComponent;
  look?: "plain" | "primary" | "danger";
};

/** A card row's button: sans words after a muted icon. Primary marks the one step to take next. */
export function ActionButton({ icon, look = "plain", ...props }: ActionButtonProps) {
  return (
    <Button
      variant={look === "primary" ? "primary" : "outline"}
      {...props}
      icon={
        icon && (
          <span
            aria-hidden="true"
            {...stylex.props(
              styles.actionIcon,
              look === "danger" && styles.actionIconDanger,
              look === "primary" && styles.actionIconPrimary,
            )}
          >
            <Icon icon={icon} size={14} />
          </span>
        )
      }
      style={[styles.action, look !== "plain" && actionLooks[look]]}
    />
  );
}

/** A hero diagram on a card: where things come from, the line they travel, and inkling. */
export function Flow({ children }: { children: ReactNode }) {
  return <div {...stylex.props(flow.row)}>{children}</div>;
}

export function FlowNode({
  icon,
  title,
  detail,
  mono,
  strong,
}: {
  icon: IconComponent;
  title: string;
  detail: string;
  mono?: boolean;
  strong?: boolean;
}) {
  return (
    <div {...stylex.props(flow.node)}>
      <span aria-hidden="true" {...stylex.props(flow.icon, strong && flow.iconStrong)}>
        <Icon icon={icon} size={26} />
      </span>
      <span {...stylex.props(flow.title)}>{title}</span>
      <span title={detail} {...stylex.props(flow.detail, mono && flow.detailMono)}>
        {detail}
      </span>
    </div>
  );
}

export function FlowLink({ tone, label }: { tone: keyof typeof flowTones; label: string }) {
  return (
    <div {...stylex.props(flow.link, flowTones[tone])}>
      <span role="status" {...stylex.props(flow.linkLabel, flowLabels[tone])}>
        {label}
      </span>
    </div>
  );
}

/** A secondary step: underlined text beside a button or in a sentence. */
export function TextAction(props: Omit<ComponentProps<typeof Button>, "variant" | "style">) {
  return <Button variant="quiet" {...props} style={styles.textAction} />;
}

export { settingsText, inset };
