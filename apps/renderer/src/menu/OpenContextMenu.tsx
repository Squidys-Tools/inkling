import { Menu } from "@base-ui/react/menu";
import {
  ArrowUpRightIcon,
  BookmarkIcon,
  CheckIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  ChevronUpIcon,
  CopyIcon,
  EditIcon,
  FileTextIcon,
  FolderIcon,
  Icon,
  ImageIcon,
  LinkIcon,
  PaletteIcon,
  ShuffleIcon,
  TrashIcon,
  UndoIcon,
} from "@inkling/ui/icons";
import * as stylex from "@stylexjs/stylex";
import { color, font, motion, radius, space, spaceColor, text } from "@inkling/ui/tokens.stylex";
import { useEffect, useMemo, useRef } from "react";
import { closeContextMenu as close, type OpenMenu as Open } from "./contextMenu.tsx";
import { presentMenu, type MenuAction } from "./presentation.ts";

function actionIcon(id: string) {
  if (/^(space:|allow:|add:)|^remove-here$/.test(id)) return BookmarkIcon;
  switch (id) {
    case "restore":
      return UndoIcon;
    case "archive":
    case "delete":
      return TrashIcon;
    case "folder":
      return FolderIcon;
    case "copy-image":
      return ImageIcon;
    case "copy":
      return CopyIcon;
    case "original":
      return LinkIcon;
    case "open":
      return ArrowUpRightIcon;
    case "rename":
      return EditIcon;
    case "color":
      return PaletteIcon;
    case "up":
      return ChevronUpIcon;
    case "down":
      return ChevronDownIcon;
    case "shuffle":
      return ShuffleIcon;
    default:
      return FileTextIcon;
  }
}

/** A Space's colors as one row of swatches, the current one marked. */
function Swatches({ items, menu }: { items: MenuAction[]; menu: Open }) {
  const current = items.find((item) => item.checked)?.id ?? null;
  return (
    <Menu.RadioGroup value={current} aria-label="Color" {...stylex.props(styles.swatches)}>
      <span {...stylex.props(styles.swatchesIcon)}>
        <Icon icon={PaletteIcon} size={15} />
      </span>
      {items.map((item) => {
        const hue = item.id.slice("color:".length);
        return (
          // oxlint-disable-next-line inkling/named-control -- the `choose` command picks a menu item by id.
          <Menu.RadioItem
            key={item.id}
            value={item.id}
            label={item.label}
            aria-label={item.label}
            title={item.label}
            disabled={item.enabled === false}
            onClick={() => close(menu, item.id)}
            className={(state) =>
              stylex.props(styles.swatch, state.highlighted && styles.swatchHighlighted)
                .className ?? ""
            }
          >
            <span
              {...stylex.props(
                styles.dot,
                Object.hasOwn(swatchHues, hue) && swatchHues[hue as keyof typeof swatchHues],
                item.checked && styles.dotChecked,
              )}
            >
              {item.checked && <Icon icon={CheckIcon} size={12} strokeWidth={3} />}
            </span>
          </Menu.RadioItem>
        );
      })}
    </Menu.RadioGroup>
  );
}

function Action({ item, menu }: { item: MenuAction; menu: Open }) {
  return (
    // oxlint-disable-next-line inkling/named-control -- the `choose` command picks a menu item by id.
    <Menu.Item
      disabled={item.enabled === false}
      onClick={() => close(menu, item.id)}
      className={(state) =>
        stylex.props(
          styles.item,
          item.destructive && styles.destructive,
          state.highlighted && styles.highlighted,
          state.disabled && styles.disabled,
        ).className ?? ""
      }
    >
      <Icon icon={actionIcon(item.id)} size={15} />
      <span {...stylex.props(styles.label)}>{item.label}</span>
    </Menu.Item>
  );
}

export function OpenContextMenu({ menu }: { menu: Open }) {
  const keyboardClose = useRef(false);
  const anchor = useMemo(
    () => ({
      getBoundingClientRect: () => DOMRect.fromRect({ x: menu.x, y: menu.y, width: 0, height: 0 }),
    }),
    [menu.x, menu.y],
  );
  useEffect(() => {
    const dismiss = () => close(menu, null);
    const wheel = (event: WheelEvent) => {
      if (event.target instanceof Element && event.target.closest("[data-inkling-context-popup]"))
        return;
      dismiss();
    };
    window.addEventListener("wheel", wheel, { capture: true, passive: true });
    window.addEventListener("resize", dismiss);
    window.addEventListener("blur", dismiss);
    return () => {
      window.removeEventListener("wheel", wheel, true);
      window.removeEventListener("resize", dismiss);
      window.removeEventListener("blur", dismiss);
    };
  }, [menu]);
  return (
    <Menu.Root
      open
      modal={false}
      onOpenChange={(open, details) => {
        const event = details.event;
        // The release of the right button that opened this menu is not an outside dismissal.
        if (details.reason === "outside-press" && "button" in event && event.button === 2) return;
        if (!open) {
          keyboardClose.current = details.reason === "escape-key";
          close(menu, null);
        }
      }}
    >
      <Menu.Portal>
        <Menu.Positioner
          anchor={anchor}
          positionMethod="fixed"
          side={menu.above ? "top" : "bottom"}
          align="start"
          sideOffset={menu.above ? 8 : 2}
          collisionPadding={8}
          collisionAvoidance={{ side: "flip", align: "flip", fallbackAxisSide: "none" }}
          {...stylex.props(styles.positioner)}
        >
          <Menu.Popup
            aria-label={menu.label}
            data-inkling-context-popup=""
            finalFocus={() =>
              keyboardClose.current && menu.returnFocus?.isConnected ? menu.returnFocus : false
            }
            onFocus={(event) => {
              // Only on opening: Base UI also focuses the popup when the pointer crosses a
              // separator or disabled item, and moving to the first item then jumps the highlight.
              if (
                event.target === event.currentTarget &&
                !(
                  event.relatedTarget instanceof Node &&
                  event.currentTarget.contains(event.relatedTarget)
                )
              )
                event.currentTarget
                  .querySelector<HTMLElement>(
                    '[role="menuitem"]:not([aria-disabled="true"]):not([data-disabled])',
                  )
                  ?.focus({ preventScroll: true });
            }}
            onContextMenu={(event) => event.preventDefault()}
            onKeyDown={(event) => {
              if (event.key !== "Tab") return;
              event.preventDefault();
              close(menu, null);
              if (menu.returnFocus?.isConnected) menu.returnFocus.focus({ preventScroll: true });
            }}
            {...stylex.props(styles.popup, menu.opaque && styles.opaque)}
          >
            {presentMenu(menu.items).map((item, index) =>
              item.type === "separator" ? (
                // oxlint-disable-next-line react/no-array-index-key -- separators have no identity and the list never reorders while open.
                <Menu.Separator key={`separator-${index}`} {...stylex.props(styles.separator)} />
              ) : item.type === "colors" ? (
                <Swatches key="colors" items={item.items} menu={menu} />
              ) : item.type === "spaces" ? (
                <Menu.SubmenuRoot key="spaces">
                  <Menu.SubmenuTrigger
                    className={(state) =>
                      stylex.props(
                        styles.item,
                        (state.highlighted || state.open) && styles.highlighted,
                      ).className ?? ""
                    }
                  >
                    <Icon icon={BookmarkIcon} size={15} />
                    <span {...stylex.props(styles.label)}>Keep in a Pile</span>
                    <Icon icon={ChevronRightIcon} size={13} />
                  </Menu.SubmenuTrigger>
                  <Menu.Portal>
                    <Menu.Positioner
                      sideOffset={4}
                      align="start"
                      collisionPadding={8}
                      {...stylex.props(styles.positioner)}
                    >
                      <Menu.Popup
                        aria-label="Pile and Trail actions"
                        data-inkling-context-popup=""
                        onContextMenu={(event) => event.preventDefault()}
                        {...stylex.props(styles.popup)}
                      >
                        {item.items.map((action) => (
                          <Action key={action.id} item={action} menu={menu} />
                        ))}
                      </Menu.Popup>
                    </Menu.Positioner>
                  </Menu.Portal>
                </Menu.SubmenuRoot>
              ) : (
                <Action key={item.id} item={item} menu={menu} />
              ),
            )}
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}

const enter = stylex.keyframes({
  from: { opacity: 0, transform: "scale(0.97)" },
  to: { opacity: 1, transform: "scale(1)" },
});
const swatchHues = stylex.create({
  orange: { backgroundColor: spaceColor.orange },
  green: { backgroundColor: spaceColor.green },
  blue: { backgroundColor: spaceColor.blue },
  pink: { backgroundColor: spaceColor.pink },
  purple: { backgroundColor: spaceColor.purple },
  yellow: { backgroundColor: spaceColor.yellow },
});

const styles = stylex.create({
  positioner: { zIndex: 1000, outline: "none" },
  popup: {
    boxSizing: "border-box",
    minWidth: "min(200px, calc(100vw - 16px))",
    maxWidth: "min(280px, calc(100vw - 16px))",
    maxHeight: "var(--available-height)",
    overflowY: "auto",
    overscrollBehavior: "contain",
    padding: "5px",
    borderRadius: radius.tile,
    borderWidth: 1,
    borderStyle: "solid",
    borderColor: color.glassEdge,
    backgroundColor: color.glass,
    // oxlint-disable-next-line inkling/one-glass -- menus kept their lighter glass from before Glass; moving them onto it is a design call.
    backdropFilter: "blur(20px) saturate(1.4)",
    boxShadow: `0 12px 32px ${color.shadow}`,
    transformOrigin: "var(--transform-origin)",
    animationName: { default: enter, "@media (prefers-reduced-motion: reduce)": "none" },
    animationDuration: "120ms",
    animationTimingFunction: "cubic-bezier(0.23, 1, 0.32, 1)",
    outline: "none",
  },
  opaque: {
    borderColor: color.border,
    backgroundColor: color.raised,
    // oxlint-disable-next-line inkling/one-glass -- this turns the menu's glass off; it adds no layer.
    backdropFilter: "none",
  },
  item: {
    display: "flex",
    alignItems: "center",
    gap: "10px",
    height: "32px",
    paddingInline: "8px",
    borderRadius: "8px",
    fontFamily: font.body,
    fontSize: text.md,
    color: color.inkSoft,
    cursor: "pointer",
    outline: "none",
    userSelect: "none",
  },
  label: {
    flexGrow: 1,
    minWidth: 0,
    overflow: "hidden",
    textOverflow: "ellipsis",
    whiteSpace: "nowrap",
  },
  highlighted: { backgroundColor: color.overlayActive, color: color.inkStrong },
  swatches: {
    display: "flex",
    alignItems: "center",
    gap: "2px",
    height: "36px",
    paddingInline: "8px",
    color: color.inkSoft,
  },
  swatchesIcon: { display: "grid", marginRight: "10px" },
  // A 24px target around a 16px dot.
  swatch: {
    display: "grid",
    placeItems: "center",
    flexShrink: 0,
    width: "24px",
    height: "24px",
    borderRadius: radius.round,
    cursor: "pointer",
    outline: "none",
    backgroundColor: { default: "transparent", ":hover": color.overlayActive },
    transitionProperty: "background-color",
    transitionDuration: motion.micro,
  },
  swatchHighlighted: { backgroundColor: color.overlayActive },
  dot: {
    display: "grid",
    placeItems: "center",
    width: "16px",
    height: "16px",
    borderRadius: radius.round,
    color: color.window,
  },
  // A gap in the raised fill, then an ink ring, so the choice reads on every hue.
  dotChecked: { boxShadow: `0 0 0 2px ${color.raised}, 0 0 0 3.5px ${color.inkStrong}` },
  destructive: { color: color.danger },
  disabled: { opacity: 0.35, cursor: "default" },
  separator: {
    height: "1px",
    marginBlock: space.s1,
    marginInline: space.s2,
    backgroundColor: color.border,
  },
});
