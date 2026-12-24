import { expect, test } from "bun:test";
import { classifyLaunchInvocation } from "./launch-intent.ts";

test("an inbox-import invocation imports without opening a window", () => {
  expect(classifyLaunchInvocation(["inkling.exe", "--import-inbox"])).toEqual({
    importInbox: true,
    captureLink: false,
    opensWindow: false,
  });
  expect(
    classifyLaunchInvocation(["inkling.exe", "--user-data-dir=library", "--import-inbox"]),
  ).toMatchObject({ importInbox: true, opensWindow: false });
});

test("an ordinary invocation and a capture link invocation open a window", () => {
  expect(classifyLaunchInvocation(["inkling.exe"])).toMatchObject({
    importInbox: false,
    opensWindow: true,
  });
  expect(
    classifyLaunchInvocation(["inkling.exe", "inkling://capture?url=https%3A%2F%2Fexample.com%2F"]),
  ).toMatchObject({ captureLink: true, opensWindow: true });
});

test("a capture link stays user-visible intent when the same invocation imports the inbox", () => {
  expect(
    classifyLaunchInvocation([
      "inkling.exe",
      "--import-inbox",
      "inkling://capture?url=https%3A%2F%2Fexample.com%2F",
    ]),
  ).toMatchObject({ importInbox: true, captureLink: true, opensWindow: true });
});

test("the sign-in launch opens no window", () => {
  expect(classifyLaunchInvocation(["inkling.exe", "--background"])).toMatchObject({
    importInbox: false,
    opensWindow: false,
  });
});
