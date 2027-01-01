// Mock-only UI test; real adapter parity is covered by the service contract test.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Palette } from "../src/components/Palette";
import { mockService } from "../src/services/mock";
import type {
  KindFilter,
  OrganizerService,
  ProgressInfo,
} from "../src/services/organizerService";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let container: HTMLDivElement | null = null;
let root: Root | null = null;

async function flush() {
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
}

async function renderPalette(
  open: boolean,
  service: OrganizerService = mockService,
) {
  container = document.createElement("div");
  document.body.appendChild(container);
  const onClose = vi.fn();
  root = createRoot(container);
  act(() => {
    root?.render(<Palette open={open} onClose={onClose} service={service} />);
  });
  await flush();
  return { container, onClose };
}

function cleanup() {
  if (root) {
    act(() => {
      root?.unmount();
    });
  }
  if (container) {
    container.remove();
  }
  root = null;
  container = null;
}

beforeEach(async () => {
  await mockService.updateSettings({ compact: false, theme: "light" });
});

afterEach(cleanup);

async function setInputValue(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    window.HTMLInputElement.prototype,
    "value",
  )?.set;
  if (!setter) {
    throw new Error("value setter missing");
  }
  act(() => {
    setter.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await flush();
}

async function clickButton(button: HTMLButtonElement) {
  act(() => {
    button.dispatchEvent(new MouseEvent("click", { bubbles: true }));
  });
  await flush();
}

function resultNames(target: HTMLDivElement | null): string[] {
  if (!target) {
    return [];
  }
  return Array.from(target.querySelectorAll('[data-testid="result-name"]')).map(
    (el) => (el.textContent ?? "").trim(),
  );
}

function findButton(
  target: HTMLDivElement | null,
  testId: string,
): HTMLButtonElement {
  const button = target?.querySelector(`[data-testid="${testId}"]`);
  if (!(button instanceof HTMLButtonElement)) {
    throw new Error(`${testId} button missing`);
  }
  return button;
}

describe("Palette", () => {
  it("renders search, kind filters, settings, progress, and virtualized results when open", async () => {
    const { container: view } = await renderPalette(true);
    expect(view.querySelector('[data-testid="palette-search"]')).not.toBeNull();
    expect(
      view.querySelectorAll('[data-testid="palette-filters"] button').length,
    ).toBe(3);
    expect(view.querySelector('input[type="checkbox"]')).not.toBeNull();
    expect(view.querySelector("select")).not.toBeNull();
    expect(view.textContent).toContain("Index progress: 12/50 files");
    expect(resultNames(view).length).toBe(6);
  });

  it("renders nothing when closed", async () => {
    const { container: view } = await renderPalette(false);
    expect(view.querySelector('[data-testid="palette"]')).toBeNull();
  });

  it("filters results by query", async () => {
    const { container: view } = await renderPalette(true);
    const input = view.querySelector(
      '[data-testid="palette-search"]',
    ) as HTMLInputElement;
    await setInputValue(input, "file12");
    expect(resultNames(view)).toEqual(["file12.txt"]);
  });

  it("filters results by kind", async () => {
    const { container: view } = await renderPalette(true);
    const buttons =
      view.querySelectorAll('[data-testid="palette-filters"] button') ?? [];
    const folderButton = Array.from(buttons).find(
      (b) => b.textContent === "folder",
    );
    if (!(folderButton instanceof HTMLButtonElement)) {
      throw new Error("folder filter button missing");
    }
    await clickButton(folderButton);
    expect(resultNames(view)).toEqual([]);
    const fileButton = Array.from(
      view.querySelectorAll('[data-testid="palette-filters"] button') ?? [],
    ).find((b) => b.textContent === "file");
    if (!(fileButton instanceof HTMLButtonElement)) {
      throw new Error("file filter button missing");
    }
    await clickButton(fileButton);
    expect(resultNames(view).length).toBe(6);
  });

  it("focuses the search input when opened", async () => {
    const { container: view } = await renderPalette(true);
    const input = view.querySelector('[data-testid="palette-search"]');
    if (!(input instanceof HTMLInputElement)) {
      throw new Error("search input missing");
    }
    expect(document.activeElement).toBe(input);
  });

  it("calls onClose on Escape", async () => {
    const { onClose } = await renderPalette(true);
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    await flush();
    expect(onClose).toHaveBeenCalled();
  });

  it("keeps settings persisted through the mock service", async () => {
    await mockService.updateSettings({ compact: true, theme: "dark" });
    const { container: view } = await renderPalette(true);
    const checkbox = view.querySelector('input[type="checkbox"]');
    const select = view.querySelector("select");
    expect(checkbox instanceof HTMLInputElement ? checkbox.checked : null).toBe(
      true,
    );
    expect(select instanceof HTMLSelectElement ? select.value : null).toBe(
      "dark",
    );
    expect(await mockService.getSettings()).toEqual({
      compact: true,
      theme: "dark",
    });
  });

  it("indexes a folder and refreshes the results", async () => {
    const indexFolder = vi.fn(mockService.indexFolder);
    const search = vi.fn(mockService.search);
    const service: OrganizerService = { ...mockService, indexFolder, search };
    const { container: view } = await renderPalette(true, service);
    const callsBeforeIndex = search.mock.calls.length;
    const rootInput = view.querySelector('[data-testid="palette-root"]');
    if (!(rootInput instanceof HTMLInputElement)) {
      throw new Error("root input missing");
    }
    await setInputValue(rootInput, "C:\\data\\library");
    await clickButton(findButton(view, "palette-index"));
    expect(indexFolder).toHaveBeenCalledWith("C:\\data\\library");
    expect(view.textContent).toContain(
      "Indexed 50 files (0 removed)",
    );
    expect(search.mock.calls.length).toBeGreaterThan(callsBeforeIndex);
    expect(search).toHaveBeenLastCalledWith("", "all");
  });

  it("shows honest index errors and progress phases", async () => {
    const { container: view } = await renderPalette(true);
    await clickButton(findButton(view, "palette-index"));
    expect(view.querySelector('[data-testid="palette-error"]')?.textContent).toContain(
      "enter a valid folder path",
    );

    const scanningProgress: ProgressInfo = {
      indexed: 0,
      total: 0,
      phase: "scanning",
      error: null,
    };
    const scanningService: OrganizerService = {
      ...mockService,
      getProgress: vi.fn().mockResolvedValue(scanningProgress),
    };
    cleanup();
    const { container: scanningView } = await renderPalette(
      true,
      scanningService,
    );
    expect(
      scanningView.querySelector('[data-testid="palette-progress"]')?.textContent,
    ).toBe("Index progress: scanning folder");
  });

  it("shows the indexed progress error", async () => {
    const errorProgress: ProgressInfo = {
      indexed: 0,
      total: 0,
      phase: "idle",
      error: "could not scan folder",
    };
    const service: OrganizerService = {
      ...mockService,
      getProgress: vi.fn().mockResolvedValue(errorProgress),
    };
    const { container: view } = await renderPalette(true, service);
    expect(
      view.querySelector('[data-testid="palette-progress-error"]')
        ?.textContent,
    ).toContain("could not scan folder");
  });

  it("calls open and reveal actions for a result", async () => {
    const openFile = vi.fn(mockService.openFile);
    const revealFile = vi.fn(mockService.revealFile);
    const service: OrganizerService = { ...mockService, openFile, revealFile };
    const { container: view } = await renderPalette(true, service);
    const firstItem = view.querySelector('[data-testid="result-item"]');
    if (!firstItem) {
      throw new Error("result item missing");
    }
    const openButton = firstItem.querySelector('[data-testid="result-open"]');
    const revealButton = firstItem.querySelector(
      '[data-testid="result-reveal"]',
    );
    if (
      !(openButton instanceof HTMLButtonElement) ||
      !(revealButton instanceof HTMLButtonElement)
    ) {
      throw new Error("result actions missing");
    }
    await clickButton(openButton);
    expect(openFile).toHaveBeenCalledWith("dir/file1.txt");
    expect(view.textContent).toContain("Opened file1.txt");
    await clickButton(revealButton);
    expect(revealFile).toHaveBeenCalledWith("dir/file1.txt");
    expect(view.textContent).toContain("Revealed file1.txt");
  });

  it("clears a failed search, shows no stale results, and recovers on the next search", async () => {
    const search = vi.fn(
      async (query: string, kind: KindFilter = "all") => {
        if (query === "broken") {
          throw new Error("search failed");
        }
        return mockService.search(query, kind);
      },
    );
    const service: OrganizerService = { ...mockService, search };
    const { container: view } = await renderPalette(true, service);
    const input = view.querySelector('[data-testid="palette-search"]');
    if (!(input instanceof HTMLInputElement)) {
      throw new Error("search input missing");
    }
    await setInputValue(input, "broken");
    expect(
      view.querySelector('[data-testid="palette-error"]')?.textContent,
    ).toContain("search failed");
    expect(resultNames(view)).toEqual([]);
    await setInputValue(input, "file12");
    expect(view.querySelector('[data-testid="palette-error"]')).toBeNull();
    expect(resultNames(view)).toEqual(["file12.txt"]);
  });

  it("keeps settings unchanged and shows an error when saving fails", async () => {
    const updateSettings = vi
      .fn()
      .mockRejectedValue(new Error("could not save settings"));
    const service: OrganizerService = { ...mockService, updateSettings };
    const { container: view } = await renderPalette(true, service);
    const checkbox = view.querySelector('input[type="checkbox"]');
    if (!(checkbox instanceof HTMLInputElement)) {
      throw new Error("compact checkbox missing");
    }
    act(() => {
      checkbox.click();
    });
    await flush();
    expect(updateSettings).toHaveBeenCalledWith({ compact: true });
    expect(
      view.querySelector('[data-testid="palette-error"]')?.textContent,
    ).toContain("could not save settings");
    expect(checkbox.checked).toBe(false);
  });
});
