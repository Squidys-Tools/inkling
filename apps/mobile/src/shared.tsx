import type { PropsWithChildren } from "react";
import { Modal, Pressable, ScrollView, StyleSheet, Text, TextInput, View } from "react-native";

import type { DemoItem } from "./demoData";
import { colors, kindColors, kindLabels } from "./theme";

const alpha = (hex: string, suffix: string) => `${hex}${suffix}`;

export function SearchBar({
  value,
  onChange,
  large = false,
}: {
  value: string;
  onChange: (value: string) => void;
  large?: boolean;
}) {
  return (
    <View style={[styles.searchShell, large && styles.searchShellLarge]}>
      <Text style={styles.searchGlyph}>⌕</Text>
      <TextInput
        testID="search-input"
        accessibilityLabel="Search your library"
        value={value}
        onChangeText={onChange}
        placeholder="Describe something you saved"
        placeholderTextColor={colors.faint}
        style={[styles.searchInput, large && styles.searchInputLarge]}
        autoCapitalize="none"
        autoCorrect={false}
        clearButtonMode="while-editing"
      />
    </View>
  );
}

export function CaptureButton({ label = "+" }: { label?: string }) {
  return (
    <Pressable
      testID="capture-button"
      accessibilityLabel="Capture something"
      style={({ pressed }) => [styles.captureButton, pressed && styles.pressed]}
    >
      <Text style={styles.captureButtonText}>{label}</Text>
    </Pressable>
  );
}

export function KindMark({ item, subtle = false }: { item: DemoItem; subtle?: boolean }) {
  return (
    <View
      style={[
        styles.kindMark,
        { backgroundColor: alpha(kindColors[item.kind], subtle ? "22" : "2e") },
      ]}
    >
      <Text style={[styles.kindMarkText, { color: kindColors[item.kind] }]}>
        {kindLabels[item.kind]}
      </Text>
    </View>
  );
}

export function ItemMeta({ item }: { item: DemoItem }) {
  const extra =
    item.minutes !== undefined
      ? `${item.minutes} min`
      : item.pages !== undefined
        ? `${item.pages} pages`
        : (item.duration ?? item.fileSize);
  return (
    <Text numberOfLines={1} style={styles.metaText}>
      {[item.source, item.date, extra].filter(Boolean).join("  ·  ")}
    </Text>
  );
}

export function Artwork({
  item,
  height = 128,
  bare = false,
}: {
  item: DemoItem;
  height?: number;
  bare?: boolean;
}) {
  const accent = kindColors[item.kind];
  return (
    <View
      style={[
        styles.artwork,
        { height, backgroundColor: bare ? "transparent" : alpha(accent, "18") },
        item.kind === "book" && styles.bookArtwork,
      ]}
    >
      {item.kind === "image" || item.kind === "video" ? (
        <>
          <View style={[styles.artSun, { backgroundColor: alpha(accent, "66") }]} />
          <View style={[styles.artHorizon, { backgroundColor: alpha(accent, "30") }]} />
          {item.kind === "video" ? (
            <View style={styles.playBadge}>
              <Text style={styles.playBadgeText}>▶</Text>
            </View>
          ) : null}
        </>
      ) : null}

      {item.kind === "book" ? (
        <>
          <View style={[styles.bookSpine, { backgroundColor: accent }]} />
          <View style={styles.bookTitleBlock}>
            <View style={styles.bookRule} />
            <View style={[styles.bookRule, styles.bookRuleShort]} />
          </View>
        </>
      ) : null}

      {item.kind === "quote" ? <Text style={styles.quoteMark}>“</Text> : null}

      {item.kind === "article" ||
      item.kind === "note" ||
      item.kind === "post" ||
      item.kind === "pdf" ||
      item.kind === "file" ? (
        <View style={styles.lineStack}>
          <View style={[styles.textLine, { backgroundColor: alpha(accent, "55") }]} />
          <View
            style={[styles.textLine, styles.textLineMid, { backgroundColor: alpha(accent, "35") }]}
          />
          <View
            style={[
              styles.textLine,
              styles.textLineShort,
              { backgroundColor: alpha(accent, "25") },
            ]}
          />
        </View>
      ) : null}
    </View>
  );
}

export function EmptyState() {
  return (
    <View style={styles.emptyState} testID="empty-state">
      <Text style={styles.emptyTitle}>Nothing matches that yet</Text>
      <Text style={styles.emptyBody}>Try a kind, a few words, or the place it came from.</Text>
    </View>
  );
}

export function PrototypeSwitcher({
  index,
  names,
  onChange,
}: {
  index: number;
  names: string[];
  onChange: (index: number) => void;
}) {
  const previous = (index + names.length - 1) % names.length;
  const next = (index + 1) % names.length;
  return (
    <View style={styles.switcher} testID="prototype-switcher">
      <Pressable
        testID="variant-prev"
        accessibilityLabel="Previous prototype variant"
        onPress={() => onChange(previous)}
        style={({ pressed }) => [styles.switchArrow, pressed && styles.pressed]}
      >
        <Text style={styles.switchArrowText}>‹</Text>
      </Pressable>
      <View style={styles.switchLabelShell}>
        <Text testID="variant-label" style={styles.switchLabel}>
          {String.fromCharCode(65 + index)} · {names[index]}
        </Text>
      </View>
      <Pressable
        testID="variant-next"
        accessibilityLabel="Next prototype variant"
        onPress={() => onChange(next)}
        style={({ pressed }) => [styles.switchArrow, pressed && styles.pressed]}
      >
        <Text style={styles.switchArrowText}>›</Text>
      </Pressable>
    </View>
  );
}

export function DetailSheet({ item, onClose }: { item: DemoItem | null; onClose: () => void }) {
  if (!item) return null;
  return (
    <Modal visible transparent animationType="slide" onRequestClose={onClose}>
      <View style={styles.modalScrim}>
        <Pressable
          style={styles.modalBackdrop}
          onPress={onClose}
          accessibilityLabel="Close item detail"
        />
        <View style={styles.detailSheet} testID="detail-sheet">
          <View style={styles.detailHandle} />
          <ScrollView
            showsVerticalScrollIndicator={false}
            contentContainerStyle={styles.detailScroll}
          >
            <View style={styles.detailHeader}>
              <KindMark item={item} />
              <Pressable
                testID="detail-close"
                accessibilityLabel="Close"
                onPress={onClose}
                style={({ pressed }) => [styles.detailClose, pressed && styles.pressed]}
              >
                <Text style={styles.detailCloseText}>×</Text>
              </Pressable>
            </View>
            <Artwork item={item} height={190} />
            <Text style={styles.detailTitle}>{item.title}</Text>
            <ItemMeta item={item} />
            <Text style={styles.detailBody}>{item.detail}</Text>
            <View style={styles.detailActions}>
              <Pressable style={({ pressed }) => [styles.detailAction, pressed && styles.pressed]}>
                <Text style={styles.detailActionText}>Open original</Text>
              </Pressable>
              <Pressable
                style={({ pressed }) => [styles.detailActionSecondary, pressed && styles.pressed]}
              >
                <Text style={styles.detailActionSecondaryText}>Find similar</Text>
              </Pressable>
            </View>
          </ScrollView>
        </View>
      </View>
    </Modal>
  );
}

export function ScreenFrame({ children }: PropsWithChildren) {
  return <View style={styles.screenFrame}>{children}</View>;
}

const styles = StyleSheet.create({
  screenFrame: {
    flex: 1,
    backgroundColor: colors.window,
  },
  searchShell: {
    minHeight: 42,
    borderRadius: 21,
    backgroundColor: colors.surface,
    paddingHorizontal: 15,
    flexDirection: "row",
    alignItems: "center",
    gap: 9,
  },
  searchShellLarge: {
    minHeight: 54,
    borderRadius: 27,
    backgroundColor: colors.raised,
  },
  searchGlyph: {
    color: colors.muted,
    fontSize: 18,
    marginTop: -1,
  },
  searchInput: {
    flex: 1,
    color: colors.inkStrong,
    fontSize: 14,
    paddingVertical: 0,
  },
  searchInputLarge: {
    fontSize: 16,
  },
  captureButton: {
    width: 42,
    height: 42,
    borderRadius: 21,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: colors.accent,
  },
  captureButtonText: {
    color: colors.inkStrong,
    fontSize: 25,
    lineHeight: 28,
    marginTop: -2,
  },
  pressed: {
    opacity: 0.72,
    transform: [{ scale: 0.97 }],
  },
  kindMark: {
    alignSelf: "flex-start",
    borderRadius: 999,
    paddingHorizontal: 8,
    paddingVertical: 3,
  },
  kindMarkText: {
    fontSize: 10,
    fontWeight: "600",
    letterSpacing: 0.2,
  },
  metaText: {
    color: colors.muted,
    fontSize: 11,
    lineHeight: 15,
  },
  artwork: {
    position: "relative",
    overflow: "hidden",
    borderRadius: 18,
    backgroundColor: colors.raised,
  },
  artSun: {
    position: "absolute",
    width: 74,
    height: 74,
    borderRadius: 37,
    right: 18,
    top: 16,
  },
  artHorizon: {
    position: "absolute",
    left: -20,
    right: -20,
    bottom: 18,
    height: 34,
    borderRadius: 999,
    transform: [{ rotate: "-4deg" }],
  },
  playBadge: {
    position: "absolute",
    left: 16,
    bottom: 14,
    width: 34,
    height: 34,
    borderRadius: 17,
    backgroundColor: colors.playScrim,
    alignItems: "center",
    justifyContent: "center",
  },
  playBadgeText: {
    color: colors.inkStrong,
    fontSize: 13,
    marginLeft: 2,
  },
  bookArtwork: {
    backgroundColor: colors.bookPaper,
  },
  bookSpine: {
    position: "absolute",
    left: 0,
    top: 0,
    bottom: 0,
    width: 18,
  },
  bookTitleBlock: {
    position: "absolute",
    left: 34,
    top: 24,
    right: 24,
    gap: 10,
  },
  bookRule: {
    height: 2,
    borderRadius: 1,
    backgroundColor: colors.bookFoil,
    opacity: 0.8,
  },
  bookRuleShort: {
    width: "62%",
    opacity: 0.45,
  },
  quoteMark: {
    position: "absolute",
    left: 14,
    top: -6,
    color: colors.quoteMark,
    fontFamily: "Georgia",
    fontSize: 92,
    opacity: 0.72,
  },
  lineStack: {
    position: "absolute",
    left: 18,
    right: 18,
    top: 22,
    gap: 11,
  },
  textLine: {
    height: 7,
    borderRadius: 4,
  },
  textLineMid: {
    width: "82%",
  },
  textLineShort: {
    width: "48%",
  },
  emptyState: {
    marginTop: 52,
    alignItems: "center",
    paddingHorizontal: 32,
  },
  emptyTitle: {
    color: colors.inkStrong,
    fontSize: 17,
    fontWeight: "600",
  },
  emptyBody: {
    marginTop: 8,
    color: colors.muted,
    fontSize: 13,
    lineHeight: 19,
    textAlign: "center",
  },
  switcher: {
    position: "absolute",
    left: 76,
    right: 76,
    bottom: 22,
    height: 46,
    borderRadius: 23,
    backgroundColor: colors.switcherGlass,
    borderWidth: 1,
    borderColor: colors.borderStrong,
    flexDirection: "row",
    alignItems: "center",
    shadowColor: colors.shadow,
    shadowOpacity: 0.42,
    shadowRadius: 18,
    shadowOffset: { width: 0, height: 8 },
  },
  switchArrow: {
    width: 46,
    height: 46,
    borderRadius: 23,
    alignItems: "center",
    justifyContent: "center",
  },
  switchArrowText: {
    color: colors.ink,
    fontSize: 27,
    marginTop: -3,
  },
  switchLabelShell: {
    flex: 1,
    alignItems: "center",
  },
  switchLabel: {
    color: colors.inkSoft,
    fontSize: 11,
    fontWeight: "600",
    letterSpacing: 0.2,
  },
  modalScrim: {
    flex: 1,
    backgroundColor: colors.scrim,
    justifyContent: "flex-end",
  },
  modalBackdrop: {
    flex: 1,
  },
  detailSheet: {
    minHeight: "68%",
    maxHeight: "86%",
    borderTopLeftRadius: 30,
    borderTopRightRadius: 30,
    backgroundColor: colors.frame,
    borderTopWidth: 1,
    borderColor: colors.borderStrong,
  },
  detailHandle: {
    alignSelf: "center",
    width: 38,
    height: 4,
    borderRadius: 2,
    backgroundColor: colors.borderStrong,
    marginTop: 10,
  },
  detailScroll: {
    padding: 22,
    paddingBottom: 38,
    gap: 16,
  },
  detailHeader: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
  },
  detailClose: {
    width: 34,
    height: 34,
    borderRadius: 17,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: colors.surface,
  },
  detailCloseText: {
    color: colors.inkSoft,
    fontSize: 24,
    marginTop: -2,
  },
  detailTitle: {
    color: colors.inkStrong,
    fontSize: 27,
    lineHeight: 32,
    fontWeight: "700",
    letterSpacing: -0.6,
  },
  detailBody: {
    color: colors.inkSoft,
    fontSize: 16,
    lineHeight: 25,
  },
  detailActions: {
    flexDirection: "row",
    gap: 10,
    marginTop: 8,
  },
  detailAction: {
    flex: 1,
    minHeight: 46,
    borderRadius: 23,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: colors.accent,
  },
  detailActionText: {
    color: colors.inkStrong,
    fontSize: 14,
    fontWeight: "700",
  },
  detailActionSecondary: {
    flex: 1,
    minHeight: 46,
    borderRadius: 23,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: colors.surface,
  },
  detailActionSecondaryText: {
    color: colors.inkSoft,
    fontSize: 14,
    fontWeight: "600",
  },
});
