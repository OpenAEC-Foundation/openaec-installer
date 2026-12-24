import { expect, it } from "vitest";
import { restore } from "./preferences";

it("houdt wat klopt en laat de rest vallen", () => {
  expect(restore({ theme: "blueprint", textSize: "large", language: "en" })).toMatchObject({ theme: "blueprint", textSize: "large", language: "en" });
  expect(restore({ theme: "forge" }).theme).toBe("dark");
  expect(restore({ theme: "pink", textSize: 3, language: null })).toEqual({ theme: "light", textSize: "standard", language: "auto", openTabs: { open: [], active: "apps" } });
});
