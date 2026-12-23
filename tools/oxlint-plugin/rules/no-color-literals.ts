import { defineRule, type Ranged } from "@oxlint/plugins";
import { styleProperty } from "./stylex.ts";

const COLOR = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?|oklch|oklab|lab|lch|color-mix)\(/iu;

// CSS named colors. transparent, currentColor and inherit are not colors of their own, so they pass.
const NAMED = new RegExp(
  `(?<![\\w-])(?:${[
    "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue",
    "blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk",
    "crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki",
    "darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen",
    "darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue",
    "dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite",
    "gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki",
    "lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan",
    "lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen",
    "lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen",
    "magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen",
    "mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream",
    "mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid",
    "palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum",
    "powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown",
    "seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen",
    "steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow yellowgreen",
  ]
    .join(" ")
    .replaceAll(" ", "|")})(?![\\w-])`,
  "iu",
);
// Properties that take a color, so a font or animation that shares a color's name passes.
const COLOR_PROPERTY =
  /color|background|border|outline|shadow|fill|stroke|decoration|mask|filter/iu;

export default defineRule({
  meta: {
    type: "problem",
    docs: {
      description:
        "Colors live in packages/ui/src/tokens.stylex.ts and themes.ts, and the site's in apps/site/src/tokens.stylex.ts; use a role from them.",
    },
  },
  create(context) {
    const namedColor = (node: Ranged, value: string) => {
      if (!NAMED.test(value)) return false;
      const property = styleProperty(node);
      return property !== null && COLOR_PROPERTY.test(property);
    };
    const check = (node: Ranged, value: string) => {
      if (!COLOR.test(value) && !namedColor(node, value)) return;
      context.report({
        node,
        message: "Use a color role from tokens.stylex.ts instead of a color value.",
      });
    };
    return {
      Literal(node) {
        if (typeof node.value === "string") check(node, node.value);
      },
      TemplateElement(node) {
        check(node, node.value.raw);
      },
    };
  },
});
