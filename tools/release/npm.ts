// Publishes the package behind `npx inkling-app@latest triage`, built with the nightly that just
// shipped. Until a maintainer has published it once by hand there is nothing to publish to: npm
// trusts a workflow only for a package that exists. See docs/operations/development.md.
import { $ } from "bun";

const [archive] = process.argv.slice(2);
if (!archive) throw new Error("Name the packed package.");
const { ok, status } = await fetch("https://registry.npmjs.org/inkling-app");
if (status === 404)
  console.log("::notice::inkling-app is not on npm yet, so it was not published.");
else if (!ok) throw new Error(`npm answered ${status}.`);
// Without a tag of its own, npm refuses a version with a suffix.
else await $`npm publish ./${archive} --access public --tag latest`;
