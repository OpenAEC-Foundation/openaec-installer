import { expect, it } from "vitest";
import { earlierLook } from "./look";

it("neemt over wat een eerdere versie bewaarde, en laat de rest vallen", () => {
  expect(earlierLook({ theme: "blueprint", textSize: "large", language: "en", openTabs: {} })).toEqual({ theme: "blueprint", textSize: "large", language: "en" });
  expect(earlierLook({ theme: "forge" })).toEqual({ theme: "dark" });
  expect(earlierLook({ theme: "pink", textSize: 3, language: null })).toEqual({});
});
