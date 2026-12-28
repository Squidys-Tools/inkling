import * as stylex from "@stylexjs/stylex";
import type { ReactNode } from "react";
import { reveal, useReveal } from "../landing/scrollMotion.ts";
import { chapter } from "./editorial.ts";

/** One hairline-divided chapter: its number and heading held on the left, its words on the right. */
export function Chapter({
  id,
  number,
  title,
  accent,
  children,
}: {
  id?: string;
  number: string;
  title: string;
  accent?: string;
  children: ReactNode;
}) {
  const [ref, shown] = useReveal<HTMLElement>();
  return (
    <section
      id={id}
      ref={ref}
      aria-labelledby={id ? `${id}-title` : undefined}
      {...stylex.props(chapter.row, reveal.hidden, shown && reveal.shown)}
    >
      <div {...stylex.props(chapter.aside)}>
        <span {...stylex.props(chapter.number)}>{number}</span>
        <h2 id={id ? `${id}-title` : undefined} {...stylex.props(chapter.heading)}>
          {title}
          {accent && (
            <>
              {" "}
              <em {...stylex.props(chapter.accent)}>{accent}</em>
            </>
          )}
        </h2>
      </div>
      <div {...stylex.props(chapter.body)}>{children}</div>
    </section>
  );
}

/** A short sheet of label and answer pairs on hairlines. */
export function Facts({ rows }: { rows: readonly (readonly [string, ReactNode])[] }) {
  return (
    <dl {...stylex.props(chapter.facts)}>
      {rows.map(([term, value]) => (
        <div key={term} {...stylex.props(chapter.fact)}>
          <dt {...stylex.props(chapter.term)}>{term}</dt>
          <dd {...stylex.props(chapter.value)}>{value}</dd>
        </div>
      ))}
    </dl>
  );
}
