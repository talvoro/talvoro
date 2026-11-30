import { describe, expect, it } from "vitest";

import { isPaletteShortcut } from "./command-palette";

const press = (key: string, modifiers: { metaKey?: boolean; ctrlKey?: boolean; altKey?: boolean } = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  altKey: false,
  ...modifiers,
});

describe("isPaletteShortcut", () => {
  it("matches Cmd+K and Ctrl+K, with or without Shift's capital K", () => {
    expect(isPaletteShortcut(press("k", { metaKey: true }))).toBe(true);
    expect(isPaletteShortcut(press("k", { ctrlKey: true }))).toBe(true);
    expect(isPaletteShortcut(press("K", { ctrlKey: true }))).toBe(true);
  });

  it("ignores K without a modifier, other keys, and Alt combinations", () => {
    expect(isPaletteShortcut(press("k"))).toBe(false);
    expect(isPaletteShortcut(press("j", { ctrlKey: true }))).toBe(false);
    expect(isPaletteShortcut(press("k", { ctrlKey: true, altKey: true }))).toBe(false);
  });
});
