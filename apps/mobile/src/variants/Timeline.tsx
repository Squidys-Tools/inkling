// Variant C: a spare chronological reading list with almost no card chrome.
import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";

import type { DemoItem } from "../demoData";
import { Artwork, CaptureButton, EmptyState, ItemMeta, SearchBar } from "../shared";
import { colors, kindColors, kindLabels } from "../theme";
import type { VariantProps } from "../variantProps";

function TimelineRow({ item, onOpen }: { item: DemoItem; onOpen: (item: DemoItem) => void }) {
  const visual = item.kind === "image" || item.kind === "video" || item.kind === "book";
  return (
    <Pressable
      testID={`item-card-${item.id}`}
      accessibilityLabel={item.title}
      onPress={() => onOpen(item)}
      style={({ pressed }) => [styles.row, pressed && styles.pressed]}
    >
      <View style={styles.dateRail}>
        <Text style={styles.dateText}>{item.date}</Text>
        <View style={[styles.railDot, { backgroundColor: kindColors[item.kind] }]} />
      </View>
      <View style={styles.rowBody}>
        <View style={styles.rowTopline}>
          <Text style={[styles.kindText, { color: kindColors[item.kind] }]}>
            {kindLabels[item.kind]}
          </Text>
          <Text style={styles.sourceText}>{item.source}</Text>
        </View>
        <Text
          numberOfLines={visual ? 2 : 3}
          style={[styles.rowTitle, item.kind === "quote" && styles.quoteTitle]}
        >
          {item.kind === "quote" ? `“${item.excerpt}”` : item.title}
        </Text>
        {item.kind !== "quote" ? (
          <Text numberOfLines={2} style={styles.rowExcerpt}>
            {item.excerpt}
          </Text>
        ) : null}
        {visual ? <Artwork item={item} height={item.kind === "book" ? 116 : 104} /> : null}
        <ItemMeta item={item} />
      </View>
    </Pressable>
  );
}

export function Timeline({ items, query, onQueryChange, onOpen }: VariantProps) {
  return (
    <View style={styles.screen}>
      <View style={styles.fixedHeader}>
        <View style={styles.headerRow}>
          <Text style={styles.appName}>inkling</Text>
          <CaptureButton />
        </View>
        <SearchBar value={query} onChange={onQueryChange} />
      </View>
      <ScrollView
        showsVerticalScrollIndicator={false}
        contentContainerStyle={styles.scrollContent}
        keyboardShouldPersistTaps="handled"
      >
        <View style={styles.timelineIntro}>
          <Text style={styles.timelineLabel}>Today</Text>
          <View style={styles.timelineRule} />
        </View>
        {items.length === 0 ? (
          <EmptyState />
        ) : (
          items.map((item) => <TimelineRow key={item.id} item={item} onOpen={onOpen} />)
        )}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: {
    flex: 1,
    backgroundColor: colors.window,
  },
  fixedHeader: {
    paddingHorizontal: 18,
    paddingTop: 62,
    paddingBottom: 12,
    gap: 15,
    backgroundColor: colors.window,
  },
  headerRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
  },
  appName: {
    color: colors.inkStrong,
    fontSize: 20,
    fontWeight: "800",
    letterSpacing: -0.7,
  },
  scrollContent: {
    paddingHorizontal: 18,
    paddingTop: 6,
    paddingBottom: 112,
  },
  timelineIntro: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    marginBottom: 10,
  },
  timelineLabel: {
    color: colors.faint,
    fontSize: 11,
    fontWeight: "700",
    letterSpacing: 0.4,
    textTransform: "uppercase",
  },
  timelineRule: {
    flex: 1,
    height: 1,
    backgroundColor: colors.border,
  },
  row: {
    flexDirection: "row",
    paddingVertical: 18,
    borderBottomWidth: 1,
    borderBottomColor: colors.border,
    gap: 14,
  },
  pressed: {
    opacity: 0.7,
  },
  dateRail: {
    width: 48,
    alignItems: "flex-start",
    gap: 8,
  },
  dateText: {
    color: colors.faint,
    fontSize: 10,
    fontWeight: "600",
  },
  railDot: {
    width: 7,
    height: 7,
    borderRadius: 4,
    marginLeft: 1,
  },
  rowBody: {
    flex: 1,
    gap: 8,
  },
  rowTopline: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    gap: 12,
  },
  kindText: {
    fontSize: 11,
    fontWeight: "700",
  },
  sourceText: {
    flex: 1,
    color: colors.faint,
    fontSize: 11,
    textAlign: "right",
  },
  rowTitle: {
    color: colors.inkStrong,
    fontSize: 20,
    lineHeight: 25,
    fontWeight: "700",
    letterSpacing: -0.6,
  },
  quoteTitle: {
    color: colors.quoteInk,
    fontFamily: "Georgia",
    fontSize: 22,
    lineHeight: 30,
    fontWeight: "400",
    letterSpacing: -0.2,
  },
  rowExcerpt: {
    color: colors.inkSoft,
    fontSize: 13,
    lineHeight: 19,
  },
});
