// Mock-only UI test; real adapter parity is covered by the service contract test.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Palette } from "../src/components/Palette";
import { mockService } from "../src/services/mock";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement | null = null;
let root: Root | null = null;

function renderPalette(open: boolean) {
  container = document.createElement("div");
  document.body.appendChild(container);
  const onClose = vi.fn();
  root = createRoot(container);
  act(() => {
    root.render(<Palette open={open} onClose={onClose} />);
  });
  return { container, onClose };
}

function cleanup() {
  if (root) {
    act(() => {
      root.unmount();
    });
  }
  if (container) {
    container.remove();
  }
}

beforeEach(() => {
  mockService.updateSettings({ compact: false, theme: "light" });
});

afterEach(cleanup);

function setInputValue(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value")?.set;
  if (!setter) {
    throw new Error("value setter missing");
  }
  act(() => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
}

function clickButton(button: HTMLButtonElement) {
  act(() => {
    button.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
}

function resultNames(container: HTMLDivElement | null): string[] {
  if (!container) {
    return [];
  }
  return Array.from(container.querySelectorAll('[data-testid="result-item"]')).map(
    (el) => (el.textContent ?? "").trim(),
  );
}

describe("Palette", () => {
  it("renders search, kind filters, settings, progress, and virtualized results when open", () => {
    const { container } = renderPalette(true);
    expect(container?.querySelector('[data-testid="palette-search"]')).not.toBeNull();
    expect(container?.querySelectorAll('[data-testid="palette-filters"] button').length).toBe(3);
    expect(container?.querySelector('input[type="checkbox"]')).not.toBeNull();
    expect(container?.querySelector("select")).not.toBeNull();
    expect(container?.textContent).toContain("Index progress: 12/50 files");
    expect(resultNames(container).length).toBe(6);
  });

  it("renders nothing when closed", () => {
    const { container } = renderPalette(false);
    expect(container?.querySelector('[data-testid="palette"]')).toBeNull();
  });

  it("filters results by query", () => {
    const { container } = renderPalette(true);
    const input = container?.querySelector('[data-testid="palette-search"]') as HTMLInputElement;
    setInputValue(input, "docs");
    expect(resultNames(container)).toEqual(["docs"]);
  });

  it("filters results by kind", () => {
    const { container } = renderPalette(true);
    const buttons = container?.querySelectorAll('[data-testid="palette-filters"] button') ?? [];
    const folderButton = Array.from(buttons).find((b) => b.textContent === "folder") as HTMLButtonElement | undefined;
    if (!folderButton) {
      throw new Error("folder filter button missing");
    }
    clickButton(folderButton);
    expect(resultNames(container)).toEqual(["docs", "assets"]);
  });

  it("focuses the search input when opened", () => {
    const { container } = renderPalette(true);
    const input = container?.querySelector('[data-testid="palette-search"]') as HTMLInputElement | null;
    if (!input) {
      throw new Error("search input missing");
    }
    expect(document.activeElement).toBe(input);
  });

  it("calls onClose on Escape", () => {
    const { onClose } = renderPalette(true);
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(onClose).toHaveBeenCalled();
  });

  it("keeps settings persisted through the mock service", () => {
    mockService.updateSettings({ compact: true, theme: "dark" });
    const { container } = renderPalette(true);
    const checkbox = container?.querySelector('input[type="checkbox"]') as HTMLInputElement | null;
    expect(checkbox?.checked).toBe(true);
    const select = container?.querySelector("select") as HTMLSelectElement | null;
    expect(select?.value).toBe("dark");
    expect(mockService.getSettings()).toEqual({ compact: true, theme: "dark" });
  });
});
