// Variant B: a spacious shelf of editorial rows, closer to browsing physical objects.
import { Pressable, ScrollView, StyleSheet, Text, View } from "react-native";

import type { DemoItem } from "../demoData";
import { Artwork, CaptureButton, EmptyState, ItemMeta, KindMark, SearchBar } from "../shared";
import { colors } from "../theme";
import type { VariantProps } from "../variantProps";

function ShelfCard({
  item,
  large,
  onOpen,
}: {
  item: DemoItem;
  large?: boolean;
  onOpen: (item: DemoItem) => void;
}) {
  return (
    <Pressable
      testID={`item-card-${item.id}`}
      accessibilityLabel={item.title}
      onPress={() => onOpen(item)}
      style={({ pressed }) => [
        styles.shelfCard,
        large && styles.shelfCardLarge,
        pressed && styles.pressed,
      ]}
    >
      <Artwork item={item} height={large ? 174 : 136} />
      <View style={styles.shelfCardBody}>
        <KindMark item={item} subtle />
        <Text numberOfLines={2} style={[styles.shelfTitle, large && styles.shelfTitleLarge]}>
          {item.title}
        </Text>
        <ItemMeta item={item} />
      </View>
    </Pressable>
  );
}

function ShelfSection({
  title,
  items,
  large = false,
  onOpen,
}: {
  title: string;
  items: DemoItem[];
  large?: boolean;
  onOpen: (item: DemoItem) => void;
}) {
  if (items.length === 0) return null;
  return (
    <View style={styles.section}>
      <View style={styles.sectionHeader}>
        <Text style={styles.sectionTitle}>{title}</Text>
        <Text style={styles.sectionCount}>{items.length}</Text>
      </View>
      <ScrollView
        horizontal
        showsHorizontalScrollIndicator={false}
        contentContainerStyle={styles.shelfRow}
      >
        {items.map((item) => (
          <ShelfCard key={item.id} item={item} large={large} onOpen={onOpen} />
        ))}
      </ScrollView>
    </View>
  );
}

export function Shelf({ items, query, onQueryChange, onOpen }: VariantProps) {
  const fresh = items.slice(0, 5);
  const words = items.filter((item) =>
    ["article", "note", "quote", "pdf", "book"].includes(item.kind),
  );
  const pictures = items.filter((item) => ["image", "video", "post"].includes(item.kind));

  return (
    <View style={styles.screen}>
      <ScrollView
        showsVerticalScrollIndicator={false}
        contentContainerStyle={styles.scrollContent}
        keyboardShouldPersistTaps="handled"
      >
        <View style={styles.hero}>
          <View style={styles.heroTopline}>
            <Text style={styles.appName}>inkling</Text>
            <CaptureButton label="+" />
          </View>
          <Text style={styles.heroTitle}>Your library, out in the open.</Text>
          <SearchBar value={query} onChange={onQueryChange} large />
        </View>

        {items.length === 0 ? (
          <EmptyState />
        ) : (
          <>
            <ShelfSection title="On the desk" items={fresh} large onOpen={onOpen} />
            <ShelfSection title="Words" items={words} onOpen={onOpen} />
            <ShelfSection title="Pictures and posts" items={pictures} onOpen={onOpen} />
          </>
        )}
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  screen: {
    flex: 1,
    backgroundColor: colors.app,
  },
  scrollContent: {
    paddingTop: 64,
    paddingBottom: 108,
    gap: 28,
  },
  hero: {
    paddingHorizontal: 20,
    gap: 20,
  },
  heroTopline: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
  },
  appName: {
    color: colors.ink,
    fontSize: 15,
    fontWeight: "700",
    letterSpacing: -0.2,
  },
  heroTitle: {
    maxWidth: 300,
    color: colors.inkStrong,
    fontSize: 38,
    lineHeight: 40,
    fontWeight: "800",
    letterSpacing: -1.8,
  },
  section: {
    gap: 12,
  },
  sectionHeader: {
    paddingHorizontal: 20,
    flexDirection: "row",
    alignItems: "baseline",
    justifyContent: "space-between",
  },
  sectionTitle: {
    color: colors.inkStrong,
    fontSize: 18,
    fontWeight: "700",
    letterSpacing: -0.4,
  },
  sectionCount: {
    color: colors.faint,
    fontSize: 12,
    fontWeight: "600",
  },
  shelfRow: {
    paddingHorizontal: 20,
    gap: 14,
    paddingBottom: 8,
  },
  shelfCard: {
    width: 188,
    borderRadius: 24,
    overflow: "hidden",
    backgroundColor: colors.surface,
    borderWidth: 1,
    borderColor: colors.border,
  },
  shelfCardLarge: {
    width: 238,
  },
  pressed: {
    opacity: 0.78,
    transform: [{ scale: 0.98 }],
  },
  shelfCardBody: {
    minHeight: 108,
    padding: 13,
    gap: 8,
  },
  shelfTitle: {
    color: colors.inkStrong,
    fontSize: 15,
    lineHeight: 19,
    fontWeight: "700",
    letterSpacing: -0.2,
  },
  shelfTitleLarge: {
    fontSize: 17,
    lineHeight: 21,
  },
});
