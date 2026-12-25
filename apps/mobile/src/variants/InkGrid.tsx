// Variant A: a dense, search-first card grid closest to inkling's desktop library.
import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";

import type { DemoItem, DemoItemKind } from "../demoData";
import { Artwork, CaptureButton, EmptyState, ItemMeta, KindMark, SearchBar } from "../shared";
import { colors, kindColors, kindLabels } from "../theme";
import type { VariantProps } from "../variantProps";

const filterKinds: DemoItemKind[] = ["article", "image", "quote", "pdf", "video", "note"];

function artHeight(item: DemoItem) {
  if (item.kind === "image" || item.kind === "video") return 142;
  if (item.kind === "book") return 156;
  if (item.kind === "quote") return 108;
  return 92;
}

function GridCard({ item, onOpen }: { item: DemoItem; onOpen: (item: DemoItem) => void }) {
  return (
    <Pressable
      testID={`item-card-${item.id}`}
      accessibilityLabel={item.title}
      onPress={() => onOpen(item)}
      style={({ pressed }) => [styles.card, pressed && styles.pressed]}
    >
      <Artwork item={item} height={artHeight(item)} />
      <View style={styles.cardBody}>
        <View style={styles.cardTopline}>
          <KindMark item={item} subtle />
        </View>
        <Text numberOfLines={2} style={styles.cardTitle}>
          {item.title}
        </Text>
        <Text numberOfLines={2} style={styles.cardExcerpt}>
          {item.excerpt}
        </Text>
        <ItemMeta item={item} />
      </View>
    </Pressable>
  );
}

export function InkGrid({ items, query, onQueryChange, onOpen }: VariantProps) {
  return (
    <View style={styles.screen}>
      <ScrollView
        showsVerticalScrollIndicator={false}
        contentContainerStyle={styles.scrollContent}
        keyboardShouldPersistTaps="handled"
      >
        <View style={styles.header}>
          <View>
            <Text style={styles.appName}>inkling</Text>
            <Text style={styles.countText}>{items.length} kept things</Text>
          </View>
          <CaptureButton />
        </View>

        <SearchBar value={query} onChange={onQueryChange} large />

        <ScrollView
          horizontal
          showsHorizontalScrollIndicator={false}
          contentContainerStyle={styles.kindRow}
        >
          {filterKinds.map((kind) => (
            <View
              key={kind}
              style={[styles.kindChip, { backgroundColor: `${kindColors[kind]}22` }]}
            >
              <Text style={[styles.kindChipText, { color: kindColors[kind] }]}>
                {kindLabels[kind]}
              </Text>
            </View>
          ))}
        </ScrollView>

        {items.length === 0 ? (
          <EmptyState />
        ) : (
          <View style={styles.grid}>
            {items.map((item) => (
              <GridCard key={item.id} item={item} onOpen={onOpen} />
            ))}
          </View>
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
  scrollContent: {
    paddingHorizontal: 16,
    paddingTop: 62,
    paddingBottom: 104,
    gap: 16,
  },
  header: {
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
  },
  appName: {
    color: colors.inkStrong,
    fontSize: 30,
    lineHeight: 34,
    fontWeight: "800",
    letterSpacing: -1,
  },
  countText: {
    marginTop: 2,
    color: colors.muted,
    fontSize: 12,
  },
  kindRow: {
    gap: 8,
    paddingRight: 20,
  },
  kindChip: {
    borderRadius: 999,
    paddingHorizontal: 11,
    paddingVertical: 7,
  },
  kindChipText: {
    fontSize: 11,
    fontWeight: "700",
  },
  grid: {
    flexDirection: "row",
    flexWrap: "wrap",
    justifyContent: "space-between",
    rowGap: 14,
  },
  card: {
    width: "48.35%",
    overflow: "hidden",
    borderRadius: 22,
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.border,
  },
  pressed: {
    opacity: 0.78,
    transform: [{ scale: 0.98 }],
  },
  cardBody: {
    padding: 12,
    gap: 7,
  },
  cardTopline: {
    minHeight: 18,
    justifyContent: "center",
  },
  cardTitle: {
    color: colors.inkStrong,
    fontSize: 14,
    lineHeight: 18,
    fontWeight: "700",
    letterSpacing: -0.2,
  },
  cardExcerpt: {
    color: colors.inkSoft,
    fontSize: 11,
    lineHeight: 15,
  },
});
