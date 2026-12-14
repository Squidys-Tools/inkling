import {
  AtSignIcon,
  BookIcon,
  BookmarkIcon,
  FileTextIcon,
  ImageIcon,
  LinkIcon,
  PlayIcon,
  SparklesIcon,
} from "../icons/lunicons/index.ts";
import { Icon, type IconComponent } from "../icons/Icon.tsx";
import type { ItemKind } from "../library/cardModel.ts";

const icons: Record<ItemKind, IconComponent> = {
  Article: LinkIcon,
  Image: ImageIcon,
  Note: SparklesIcon,
  PDF: FileTextIcon,
  Quote: BookmarkIcon,
  Video: PlayIcon,
  Post: AtSignIcon,
  Book: BookIcon,
  File: SparklesIcon,
};

export function KindIcon({ kind, size = 13 }: { kind: ItemKind; size?: number }) {
  return <Icon icon={icons[kind]} size={size} aria-hidden="true" />;
}
