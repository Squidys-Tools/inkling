import { Icon, PlayIcon } from "inkling-ui/icons";
import * as stylex from "@stylexjs/stylex";
import { Fragment } from "react";
import { cardColor, color, font, radius, text } from "inkling-ui/tokens.stylex";
import {
  formatDuration,
  type PostArt,
  type PostAuthor,
  type PostMedia,
  type PostPart,
} from "../library/cardModel.ts";
import { bodyClamp, layouts, styles, x } from "./postArtworkStyles.ts";

/**
 * `card` is the grid's post at its own height; `stage` is the item view's, sized as X's post detail.
 */
export type PostLayout = "card" | "stage";

/**
 * A drawn post, in inkling's own surface and ink: the card never loads X's embed, which only the
 * item view plays. Where it came from is the card's meta line, so no brand mark is drawn here.
 */
export function PostArtwork({
  post,
  layout = "card",
  style,
}: {
  post: PostArt;
  layout?: PostLayout;
  style?: stylex.StyleXStyles;
}) {
  const stage = layout === "stage";
  return (
    <div
      {...stylex.props(styles.art, layouts[layout], style)}
      aria-hidden={stage ? undefined : true}
    >
      <div {...stylex.props(styles.header, stage && x.header)}>
        <Avatar author={post} size="large" stage={stage} />
        <div {...stylex.props(styles.who)}>
          <div {...stylex.props(styles.nameRow)}>
            <span {...stylex.props(styles.name, stage && x.line)}>{post.displayName}</span>
            {post.verified && <VerifiedBadge stage={stage} />}
          </div>
          <div {...stylex.props(styles.handle, stage && x.line)}>
            {post.handle}
            {post.published && ` · ${post.published}`}
          </div>
        </div>
      </div>
      {post.replyTo && (
        <p {...stylex.props(styles.context, stage && x.context)}>
          Replying to <span {...stylex.props(styles.link)}>@{post.replyTo}</span>
        </p>
      )}
      {post.parts.length > 0 && (
        <p {...stylex.props(styles.body, bodyClamp[layout])}>
          <PostText parts={post.parts} />
        </p>
      )}
      {post.media.length > 0 && <MediaGrid media={post.media} stage={stage} />}
      {post.quote && (
        <div {...stylex.props(styles.box, stage && x.box, styles.quote, stage && x.quote)}>
          <div {...stylex.props(styles.quoteHeader, stage && x.line)}>
            <Avatar author={post.quote} size="small" stage={stage} />
            <span {...stylex.props(styles.quoteName)}>{post.quote.displayName}</span>
            {post.quote.verified && <VerifiedBadge stage={stage} />}
            <span {...stylex.props(styles.quoteHandle)}>
              {post.quote.handle}
              {post.quote.published && ` · ${post.quote.published}`}
            </span>
          </div>
          <div {...stylex.props(styles.quoteBody)}>
            <p {...stylex.props(styles.quoteText, stage && x.quoteText)}>
              <PostText parts={post.quote.parts} />
            </p>
            {post.quote.image && (
              <img
                src={post.quote.image}
                alt=""
                loading="lazy"
                decoding="async"
                draggable={false}
                {...stylex.props(styles.quoteImage, stage && x.quoteImage)}
              />
            )}
          </div>
        </div>
      )}
      {post.linkCard && (
        <div {...stylex.props(styles.box, stage && x.box, !post.linkCard.large && styles.linkRow)}>
          {post.linkCard.image && (
            <img
              src={post.linkCard.image}
              alt=""
              loading="lazy"
              decoding="async"
              draggable={false}
              {...stylex.props(
                styles.linkImage,
                post.linkCard.large ? styles.ratio(post.linkCard.ratio) : styles.linkThumb,
                stage && !post.linkCard.large && x.linkThumb,
              )}
            />
          )}
          <div {...stylex.props(styles.linkText, stage && x.linkText)}>
            <span {...stylex.props(styles.linkTitle)}>{post.linkCard.title}</span>
            {post.linkCard.domain && (
              <small {...stylex.props(styles.linkDomain, stage && x.small)}>
                From {post.linkCard.domain}
              </small>
            )}
          </div>
        </div>
      )}
      {post.poll && (
        <div {...stylex.props(styles.poll, stage && x.poll)}>
          {post.poll.choices.map((choice) => (
            <div
              key={choice.label}
              {...stylex.props(styles.choice, stage && x.choice, choice.winner && styles.winner)}
            >
              {choice.percent !== undefined && (
                <span
                  {...stylex.props(
                    styles.bar,
                    choice.winner && styles.winningBar,
                    styles.barWidth(choice.percent),
                  )}
                />
              )}
              <span {...stylex.props(styles.choiceLabel)}>{choice.label}</span>
              {choice.percent !== undefined && (
                <span {...stylex.props(styles.choicePercent)}>{choice.percent}%</span>
              )}
            </div>
          ))}
          {post.poll.summary && (
            <small {...stylex.props(styles.pollSummary, stage && x.small)}>
              {post.poll.summary}
            </small>
          )}
        </div>
      )}
    </div>
  );
}

function PostText({ parts }: { parts: PostPart[] }) {
  let offset = 0;
  return parts.map((part) => {
    const key = offset;
    offset += part.text.length;
    return part.link ? (
      <span key={key} {...stylex.props(styles.link)}>
        {part.text}
      </span>
    ) : (
      <Fragment key={key}>{part.text}</Fragment>
    );
  });
}

function Avatar({
  author,
  size,
  stage,
}: {
  author: PostAuthor;
  size: "large" | "small";
  stage: boolean;
}) {
  const initial = Array.from(author.displayName.trim())[0]?.toLowerCase() ?? "x";
  const large = size === "large";
  return (
    <span
      {...stylex.props(
        styles.avatar,
        large ? styles.avatarLarge : styles.avatarSmall,
        stage && (large ? x.avatarLarge : x.avatarSmall),
        author.squareAvatar && (large ? styles.squareLarge : styles.squareSmall),
      )}
    >
      {initial}
      {author.avatarUrl && (
        <img
          src={author.avatarUrl}
          alt=""
          loading="lazy"
          decoding="async"
          draggable={false}
          {...stylex.props(styles.cover)}
        />
      )}
    </span>
  );
}

// Small and in ink: it says the account is verified without drawing X's colors.
function VerifiedBadge({ stage }: { stage: boolean }) {
  return (
    <svg viewBox="0 0 24 24" {...stylex.props(styles.badge, stage && x.badge)}>
      <path
        d="M12 1.6l2.6 2 3.2-.3 1 3.1 2.8 1.6-.9 3.1.9 3.1-2.8 1.6-1 3.1-3.2-.3-2.6 2-2.6-2-3.2.3-1-3.1-2.8-1.6.9-3.1-.9-3.1 2.8-1.6 1-3.1 3.2.3z"
        {...stylex.props(styles.badgeFill)}
      />
      <path
        d="M8 12.3l2.7 2.6L16.2 9.4"
        strokeWidth={2.2}
        strokeLinecap="round"
        strokeLinejoin="round"
        {...stylex.props(styles.badgeCheck)}
      />
    </svg>
  );
}

function MediaGrid({ media, stage }: { media: PostMedia[]; stage: boolean }) {
  const count = media.length;
  return (
    <div
      {...stylex.props(
        styles.box,
        stage && x.box,
        styles.media,
        styles.ratio(count === 1 ? media[0].ratio : 16 / 10),
        stage && count === 1 && x.tallest(media[0].ratio),
        count > 1 && styles.twoColumns,
        count > 2 && styles.twoRows,
      )}
    >
      {media.map((item, index) => (
        <div
          key={item.url}
          {...stylex.props(styles.tile, count === 3 && index === 0 && styles.tallTile)}
        >
          <img
            src={item.url}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            {...stylex.props(styles.cover)}
          />
          {item.kind !== "photo" && (
            <span {...stylex.props(styles.pill, stage && x.pill)}>
              {item.kind === "gif" ? (
                "GIF"
              ) : (
                <>
                  <Icon icon={PlayIcon} size={9} />
                  {item.durationSeconds !== undefined && formatDuration(item.durationSeconds)}
                </>
              )}
            </span>
          )}
        </div>
      ))}
    </div>
  );
}
