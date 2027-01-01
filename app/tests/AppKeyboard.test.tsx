// Mock-only UI test; real adapter parity is covered by the service contract test.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../src/App";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement | null = null;
let root: Root | null = null;

afterEach(() => {
  if (root) {
    act(() => {
      root.unmount();
    });
  }
  if (container) {
    container.remove();
  }
});

describe("App keyboard", () => {
  it("opens the palette on Ctrl+K and toggles it closed on a second Ctrl+K", async () => {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root.render(<App />);
    });
    expect(container.querySelector('[data-testid="palette"]')).toBeNull();
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { ctrlKey: true, key: "k" }));
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(container.querySelector('[data-testid="palette"]')).not.toBeNull();
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { ctrlKey: true, key: "k" }));
    });
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 0));
    });
    expect(container.querySelector('[data-testid="palette"]')).toBeNull();
  });
});
