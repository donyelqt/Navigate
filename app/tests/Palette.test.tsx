// Mock-only UI test; real adapter parity is covered by the service contract test.
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Palette } from "../src/components/Palette";
import { mockService } from "../src/services/mock";
import type {
  IndexedFile,
  IndexSummary,
  KindFilter,
  OrganizerService,
  ProgressInfo,
  Settings,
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

async function setSelectValue(select: HTMLSelectElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    window.HTMLSelectElement.prototype,
    "value",
  )?.set;
  if (!setter) {
    throw new Error("value setter missing");
  }
  act(() => {
    setter.call(select, value);
    select.dispatchEvent(new Event("change", { bubbles: true }));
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

  it("keeps a settings error when a later search succeeds", async () => {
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
    expect(
      view.querySelector('[data-testid="palette-error-settings"]')?.textContent,
    ).toContain("could not save settings");
    expect(checkbox.checked).toBe(false);

    const input = view.querySelector('[data-testid="palette-search"]');
    if (!(input instanceof HTMLInputElement)) {
      throw new Error("search input missing");
    }
    await setInputValue(input, "file12");
    expect(resultNames(view)).toEqual(["file12.txt"]);
    expect(
      view.querySelector('[data-testid="palette-error-settings"]')?.textContent,
    ).toContain("could not save settings");
  });

  it("ignores a stale settings response when a newer save wins", async () => {
    let resolveFirst: (value: Settings) => void = () => {};
    const updateSettings = vi
      .fn()
      .mockImplementationOnce(
        () => new Promise<Settings>((resolve) => {
          resolveFirst = resolve;
        }),
      )
      .mockImplementationOnce(() =>
        Promise.resolve({ compact: false, theme: "dark" }),
      );
    const service: OrganizerService = { ...mockService, updateSettings };
    const { container: view } = await renderPalette(true, service);
    const checkbox = view.querySelector('input[type="checkbox"]');
    const select = view.querySelector("select");
    if (!(checkbox instanceof HTMLInputElement) || !(select instanceof HTMLSelectElement)) {
      throw new Error("settings controls missing");
    }

    act(() => {
      checkbox.click();
    });
    await flush();
    expect(updateSettings).toHaveBeenCalledTimes(1);
    await setSelectValue(select, "dark");
    expect(updateSettings).toHaveBeenCalledTimes(2);
    expect(checkbox.checked).toBe(false);
    expect(select.value).toBe("dark");

    resolveFirst({ compact: true, theme: "light" });
    await flush();
    expect(checkbox.checked).toBe(false);
    expect(select.value).toBe("dark");
  });

  it("keeps the index status when final progress fails", async () => {
    let progressCalls = 0;
    const getProgress = vi.fn(async () => {
      progressCalls += 1;
      if (progressCalls === 1) {
        return { indexed: 12, total: 50, phase: "idle", error: null };
      }
      throw new Error("progress unavailable");
    });
    const indexFolder = vi.fn().mockResolvedValue({ entries: 5, removals: 0 });
    const service: OrganizerService = { ...mockService, getProgress, indexFolder };
    const { container: view } = await renderPalette(true, service);
    const rootInput = view.querySelector('[data-testid="palette-root"]');
    if (!(rootInput instanceof HTMLInputElement)) {
      throw new Error("root input missing");
    }
    await setInputValue(rootInput, "C:\\data\\library");
    await clickButton(findButton(view, "palette-index"));

    expect(view.textContent).toContain("Indexed 5 files (0 removed)");
    expect(view.querySelector('[data-testid="palette-progress"]')?.textContent).toBe(
      "Index progress: 0/0 files",
    );
    expect(
      view.querySelector('[data-testid="palette-progress-error"]')?.textContent,
    ).toContain("progress unavailable");
    expect(
      view.querySelector('[data-testid="palette-error-index"]')?.textContent,
    ).toContain("progress unavailable");
  });

  it("applies settings when progress load fails", async () => {
    const service: OrganizerService = {
      ...mockService,
      getSettings: vi.fn().mockResolvedValue({ compact: true, theme: "dark" }),
      getProgress: vi.fn().mockRejectedValue(new Error("progress unavailable")),
      search: vi.fn().mockRejectedValue(new Error("search unavailable")),
    };
    const { container: view } = await renderPalette(true, service);
    const checkbox = view.querySelector('input[type="checkbox"]');
    const select = view.querySelector("select");
    if (!(checkbox instanceof HTMLInputElement) || !(select instanceof HTMLSelectElement)) {
      throw new Error("settings controls missing");
    }
    expect(checkbox.checked).toBe(true);
    expect(select.value).toBe("dark");
    expect(
      view.querySelector('[data-testid="palette-error-load"]')?.textContent,
    ).toContain("progress unavailable");
  });

  it("clears a load error after a successful search", async () => {
    let resolveSearch: (rows: IndexedFile[]) => void = () => {};
    const search = vi.fn(
      () =>
        new Promise<IndexedFile[]>((resolve) => {
          resolveSearch = resolve;
        }),
    );
    const service: OrganizerService = {
      ...mockService,
      getSettings: vi.fn().mockResolvedValue({ compact: false, theme: "light" }),
      getProgress: vi.fn().mockRejectedValue(new Error("progress unavailable")),
      search,
    };
    const { container: view } = await renderPalette(true, service);
    expect(
      view.querySelector('[data-testid="palette-error-load"]')?.textContent,
    ).toContain("progress unavailable");

    await act(async () => {
      resolveSearch(await mockService.search("", "all"));
      await Promise.resolve();
    });
    await flush();
    expect(resultNames(view).length).toBeGreaterThan(0);
    expect(view.querySelector('[data-testid="palette-error-load"]')).toBeNull();
  });

  it("reloads and clears the load error when reopened", async () => {
    const settingsOutcomes: Array<() => Settings | Promise<Settings>> = [
      () => {
        throw new Error("first load failed");
      },
      () => ({ compact: true, theme: "dark" }),
    ];
    const progressOutcomes: Array<() => ProgressInfo | Promise<ProgressInfo>> = [
      () => {
        throw new Error("first load failed");
      },
      () => ({ indexed: 0, total: 0, phase: "idle", error: null }),
    ];
    const getSettings = vi.fn(async () => {
      const outcome = settingsOutcomes.shift();
      if (!outcome) {
        throw new Error("unexpected settings load");
      }
      return outcome();
    });
    const getProgress = vi.fn(async () => {
      const outcome = progressOutcomes.shift();
      if (!outcome) {
        throw new Error("unexpected progress load");
      }
      return outcome();
    });
    const service: OrganizerService = {
      ...mockService,
      getSettings,
      getProgress,
      search: vi.fn().mockRejectedValue(new Error("search unavailable")),
    };

    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    const onClose = vi.fn();
    const render = async (open: boolean) => {
      await act(async () => {
        root?.render(
          <Palette open={open} onClose={onClose} service={service} />,
        );
        await Promise.resolve();
      });
    };

    await render(false);
    await render(true);
    await flush();
    expect(
      container.querySelector('[data-testid="palette-error-load"]')
        ?.textContent,
    ).toContain("first load failed");

    await render(false);
    await render(true);
    await flush();

    const checkbox = container.querySelector('input[type="checkbox"]');
    const select = container.querySelector("select");
    if (
      !(checkbox instanceof HTMLInputElement) ||
      !(select instanceof HTMLSelectElement)
    ) {
      throw new Error("settings controls missing");
    }
    expect(checkbox.checked).toBe(true);
    expect(select.value).toBe("dark");
    expect(container.querySelector('[data-testid="palette-error-load"]')).toBeNull();
  });

  it("ignores a late load failure after a successful search", async () => {
    let rejectSettings: (error: Error) => void = () => {};
    let rejectProgress: (error: Error) => void = () => {};
    const getSettings = vi.fn(
      () =>
        new Promise<Settings>((_resolve, reject) => {
          rejectSettings = reject;
        }),
    );
    const getProgress = vi.fn(
      () =>
        new Promise<ProgressInfo>((_resolve, reject) => {
          rejectProgress = reject;
        }),
    );
    const initialRows = await mockService.search("", "all");
    const search = vi.fn().mockResolvedValue(initialRows);
    const service: OrganizerService = {
      ...mockService,
      getSettings,
      getProgress,
      search,
    };
    const { container: view } = await renderPalette(true, service);
    expect(resultNames(view).length).toBeGreaterThan(0);

    rejectSettings(new Error("late settings failed"));
    rejectProgress(new Error("late progress failed"));
    await flush();
    expect(view.querySelector('[data-testid="palette-error-load"]')).toBeNull();
  });

  it("ignores a stale settings load after a newer save", async () => {
    let resolveSettings: (value: Settings) => void = () => {};
    let resolveProgress: (value: ProgressInfo) => void = () => {};
    const getSettings = vi.fn(
      () =>
        new Promise<Settings>((resolve) => {
          resolveSettings = resolve;
        }),
    );
    const getProgress = vi.fn(
      () =>
        new Promise<ProgressInfo>((resolve) => {
          resolveProgress = resolve;
        }),
    );
    const updateSettings = vi.fn().mockResolvedValue({
      compact: true,
      theme: "dark",
    });
    const service: OrganizerService = {
      ...mockService,
      getSettings,
      getProgress,
      updateSettings,
    };
    const { container: view } = await renderPalette(true, service);
    const checkbox = view.querySelector('input[type="checkbox"]');
    const select = view.querySelector("select");
    if (!(checkbox instanceof HTMLInputElement) || !(select instanceof HTMLSelectElement)) {
      throw new Error("settings controls missing");
    }

    act(() => {
      checkbox.click();
    });
    await flush();
    expect(updateSettings).toHaveBeenCalledTimes(1);
    expect(checkbox.checked).toBe(true);
    expect(select.value).toBe("dark");

    resolveSettings({ compact: false, theme: "light" });
    resolveProgress({ indexed: 0, total: 0, phase: "idle", error: null });
    await flush();
    expect(checkbox.checked).toBe(true);
    expect(select.value).toBe("dark");
    expect(view.querySelector('[data-testid="palette-error-load"]')).toBeNull();
  });

  it("ignores a stale settings rejection when a newer save wins", async () => {
    let rejectFirst: (error: Error) => void = () => {};
    const updateSettings = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<Settings>((_resolve, reject) => {
            rejectFirst = reject;
          }),
      )
      .mockImplementationOnce(() =>
        Promise.resolve({ compact: false, theme: "dark" }),
      );
    const service: OrganizerService = { ...mockService, updateSettings };
    const { container: view } = await renderPalette(true, service);
    const checkbox = view.querySelector('input[type="checkbox"]');
    const select = view.querySelector("select");
    if (!(checkbox instanceof HTMLInputElement) || !(select instanceof HTMLSelectElement)) {
      throw new Error("settings controls missing");
    }

    act(() => {
      checkbox.click();
    });
    await flush();
    await setSelectValue(select, "dark");
    expect(checkbox.checked).toBe(false);
    expect(select.value).toBe("dark");

    rejectFirst(new Error("stale save failed"));
    await flush();
    expect(checkbox.checked).toBe(false);
    expect(select.value).toBe("dark");
    expect(view.querySelector('[data-testid="palette-error-settings"]')).toBeNull();
  });

  it("ignores a late poll after index completion", async () => {
    let progressCalls = 0;
    let resolvePoll: ((value: ProgressInfo) => void) | null = null;
    const getProgress = vi.fn(() => {
      progressCalls += 1;
      if (progressCalls === 1) {
        return Promise.resolve({
          indexed: 12,
          total: 50,
          phase: "idle",
          error: null,
        });
      }
      if (progressCalls === 2) {
        return new Promise<ProgressInfo>((resolve) => {
          resolvePoll = resolve;
        });
      }
      return Promise.resolve({ indexed: 5, total: 5, phase: "idle", error: null });
    });
    const indexFolder = vi.fn(
      () =>
        new Promise<IndexSummary>((resolve) => {
          setTimeout(() => resolve({ entries: 5, removals: 0 }), 250);
        }),
    );
    const service: OrganizerService = { ...mockService, getProgress, indexFolder };
    const { container: view } = await renderPalette(true, service);
    const rootInput = view.querySelector('[data-testid="palette-root"]');
    if (!(rootInput instanceof HTMLInputElement)) {
      throw new Error("root input missing");
    }
    await setInputValue(rootInput, "C:\\data\\library");
    await clickButton(findButton(view, "palette-index"));

    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 400));
      if (!resolvePoll) {
        throw new Error("progress poll did not start");
      }
      resolvePoll({ indexed: 0, total: 0, phase: "idle", error: null });
      await Promise.resolve();
    });
    await flush();
    expect(view.textContent).toContain("Indexed 5 files (0 removed)");
    expect(view.textContent).toContain("Index progress: 5/5 files");
  });

  it("clears the progress poll when unmounted mid-index", async () => {
    let resolveIndex: (value: IndexSummary) => void = () => {};
    const indexFolder = vi.fn(
      () =>
        new Promise<IndexSummary>((resolve) => {
          resolveIndex = resolve;
        }),
    );
    const service: OrganizerService = { ...mockService, indexFolder };
    const { container: view } = await renderPalette(true, service);

    vi.useFakeTimers();
    try {
      await act(async () => {
        findButton(view, "palette-index").click();
        await Promise.resolve();
      });
      expect(indexFolder).toHaveBeenCalledTimes(1);
      expect(vi.getTimerCount()).toBeGreaterThan(0);

      cleanup();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
    resolveIndex({ entries: 1, removals: 0 });
  });
});
