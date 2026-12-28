import type { EditorEvents, Extensions } from "@tiptap/core";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Markdown } from "@tiptap/markdown";
import StarterKit from "@tiptap/starter-kit";
import { normalizeNoteBody } from "./notes.ts";

/** A class name for each node the editor draws. The editor passes StyleX classes; parsing needs none. */
export type NoteClasses = {
  paragraph: string;
  heading: string;
  bulletList: string;
  orderedList: string;
  listItem: string;
  taskList: string;
  taskItem: string;
  taskItemDone: string;
  blockquote: string;
  codeBlock: string;
  code: string;
  link: string;
  horizontalRule: string;
};

const EMPTY_ATTRS: Readonly<Record<string, never>> = {};
const HEADING_LEVELS: [1, 2, 3] = [1, 2, 3];
const BASE_LINK_ATTRS = {
  target: "_blank",
  rel: "noopener noreferrer nofollow",
} as const;
const MARKDOWN_EXTENSION = Markdown.configure({ markedOptions: { gfm: true } });

const withClass = (className: string | undefined) =>
  className ? { class: className } : EMPTY_ATTRS;

const parseTaskChecked = (element: HTMLElement) => {
  const checked = element.getAttribute("data-checked");
  return checked === "" || checked === "true";
};

function createTaskItemExtension(classes?: NoteClasses) {
  const checkedClass = classes ? `${classes.taskItem} ${classes.taskItemDone}` : undefined;
  const uncheckedClass = classes?.taskItem;
  return TaskItem.extend({
    addAttributes() {
      return {
        checked: {
          default: false,
          keepOnSplit: false,
          parseHTML: parseTaskChecked,
          renderHTML: (attributes: { checked?: boolean }) =>
            classes
              ? {
                  "data-checked": attributes.checked,
                  class: attributes.checked ? checkedClass : uncheckedClass,
                }
              : { "data-checked": attributes.checked },
        },
      };
    },
  }).configure({ nested: true });
}

let cachedDefaultExtensions: Extensions | undefined;

export function noteExtensions(classes?: NoteClasses): Extensions {
  if (!classes) {
    cachedDefaultExtensions ??= [
      StarterKit.configure({
        paragraph: { HTMLAttributes: EMPTY_ATTRS },
        heading: { levels: HEADING_LEVELS, HTMLAttributes: EMPTY_ATTRS },
        bulletList: { HTMLAttributes: EMPTY_ATTRS },
        orderedList: { HTMLAttributes: EMPTY_ATTRS },
        listItem: { HTMLAttributes: EMPTY_ATTRS },
        blockquote: { HTMLAttributes: EMPTY_ATTRS },
        codeBlock: { HTMLAttributes: EMPTY_ATTRS },
        code: { HTMLAttributes: EMPTY_ATTRS },
        horizontalRule: { HTMLAttributes: EMPTY_ATTRS },
        link: {
          openOnClick: false,
          autolink: true,
          linkOnPaste: true,
          defaultProtocol: "https",
          HTMLAttributes: BASE_LINK_ATTRS,
        },
      }),
      TaskList.configure({ HTMLAttributes: EMPTY_ATTRS }),
      createTaskItemExtension(),
      MARKDOWN_EXTENSION,
    ];
    return [...cachedDefaultExtensions];
  }

  // TaskItem's node view writes rendered attributes on every update but its
  // static HTMLAttributes only once, so the checked state carries the class.
  return [
    StarterKit.configure({
      paragraph: { HTMLAttributes: withClass(classes.paragraph) },
      heading: { levels: HEADING_LEVELS, HTMLAttributes: withClass(classes.heading) },
      bulletList: { HTMLAttributes: withClass(classes.bulletList) },
      orderedList: { HTMLAttributes: withClass(classes.orderedList) },
      listItem: { HTMLAttributes: withClass(classes.listItem) },
      blockquote: { HTMLAttributes: withClass(classes.blockquote) },
      codeBlock: { HTMLAttributes: withClass(classes.codeBlock) },
      code: { HTMLAttributes: withClass(classes.code) },
      horizontalRule: { HTMLAttributes: withClass(classes.horizontalRule) },
      link: {
        openOnClick: false,
        autolink: true,
        linkOnPaste: true,
        defaultProtocol: "https",
        HTMLAttributes: classes.link
          ? { class: classes.link, ...BASE_LINK_ATTRS }
          : BASE_LINK_ATTRS,
      },
    }),
    TaskList.configure({ HTMLAttributes: withClass(classes.taskList) }),
    createTaskItemExtension(classes),
    MARKDOWN_EXTENSION,
  ];
}

function serializeDoc(
  editor: EditorEvents["update"]["editor"],
  doc: EditorEvents["update"]["transaction"]["before"],
): string {
  return normalizeNoteBody(editor.markdown?.serialize(doc.toJSON()) ?? "");
}

/**
 * Whether the note differs, after each edit, from the text it opened with (or
 * `saved`, when given) or was last saved as, both as the editor writes them.
 */
export function noteChanges(saved: string | null = null) {
  return {
    update: ({ editor, transaction }: EditorEvents["update"]) => {
      // Autofocus can add a trailing paragraph, and an update, before TipTap's
      // `create` event, so the opening text is the document before the first update.
      saved ??= serializeDoc(editor, transaction.before);
      const markdown = serializeDoc(editor, editor.state.doc);
      return { markdown, changed: markdown !== saved };
    },
    save: (markdown: string) => {
      saved = markdown;
    },
    opening: () => saved,
  };
}
