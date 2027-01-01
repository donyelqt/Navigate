import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import type {
  IndexedFile,
  KindFilter,
  OrganizerService,
  ProgressInfo,
  Settings,
} from "../services/organizerService";
import { ResultList } from "./ResultList";

interface PaletteProps {
  open: boolean;
  onClose: () => void;
  service: OrganizerService;
}

const KIND_FILTERS: KindFilter[] = ["all", "file", "folder"];
type ErrorOperation = "load" | "search" | "index" | "settings" | "action";
type OperationErrors = Partial<Record<ErrorOperation, string>>;

const IDLE_PROGRESS: ProgressInfo = {
  indexed: 0,
  total: 0,
  phase: "idle",
  error: null,
};

function setOperationError(
  current: OperationErrors,
  operation: ErrorOperation,
  message: string | null,
): OperationErrors {
  if (message === null) {
    if (!(operation in current)) {
      return current;
    }
    const next = { ...current };
    delete next[operation];
    return next;
  }
  if (current[operation] === message) {
    return current;
  }
  return { ...current, [operation]: message };
}

function errorMessage(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "unexpected error";
}

function clearLoad(current: OperationErrors): OperationErrors {
  return setOperationError(current, "load", null);
}

function progressLabel(progress: ProgressInfo): string {
  if (progress.phase === "scanning") {
    return "Index progress: scanning folder";
  }
  if (progress.phase === "indexing") {
    return `Index progress: indexing ${progress.indexed}/${progress.total} files`;
  }
  return `Index progress: ${progress.indexed}/${progress.total} files`;
}

export function Palette({ open, onClose, service }: PaletteProps) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [compact, setCompact] = useState(false);
  const [theme, setTheme] = useState<Settings["theme"]>("light");
  const [items, setItems] = useState<IndexedFile[]>([]);
  const [progress, setProgress] = useState<ProgressInfo>(IDLE_PROGRESS);
  const [root, setRoot] = useState("");
  const [indexing, setIndexing] = useState(false);
  const [errors, setErrors] = useState<OperationErrors>({});
  const [status, setStatus] = useState<string | null>(null);
  const [reloadToken, setReloadToken] = useState(0);
  const searchRef = useRef<HTMLInputElement>(null);
  const mountedRef = useRef(true);
  const settingsRequestRef = useRef(0);
  const loadGenerationRef = useRef(0);
  const searchSuccessCountRef = useRef(0);
  const pollRef = useRef<number | null>(null);
  const pollGenerationRef = useRef(0);

  function noteInteraction() {
    loadGenerationRef.current += 1;
  }

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (pollRef.current !== null) {
        window.clearInterval(pollRef.current);
        pollRef.current = null;
      }
      pollGenerationRef.current += 1;
    };
  }, []);

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    const generation = loadGenerationRef.current;
    const searchSuccessAtStart = searchSuccessCountRef.current;
    async function load() {
      const [settingsResult, progressResult] = await Promise.allSettled([
        service.getSettings(),
        service.getProgress(),
      ]);
      if (cancelled || generation !== loadGenerationRef.current) {
        return;
      }
      if (settingsResult.status === "fulfilled") {
        setCompact(settingsResult.value.compact);
        setTheme(settingsResult.value.theme);
      }
      if (progressResult.status === "fulfilled") {
        setProgress(progressResult.value);
      }
      const failures: string[] = [];
      if (settingsResult.status === "rejected") {
        failures.push(errorMessage(settingsResult.reason));
      }
      if (progressResult.status === "rejected") {
        failures.push(errorMessage(progressResult.reason));
      }
      const searchSucceededAfterLoad =
        searchSuccessCountRef.current !== searchSuccessAtStart;
      setErrors((current) =>
        setOperationError(
          current,
          "load",
          failures.length > 0 && !searchSucceededAfterLoad
            ? failures.join("; ")
            : null,
        ),
      );
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, [open, service]);

  useEffect(() => {
    if (!open) {
      return;
    }
    let cancelled = false;
    async function runSearch() {
      setErrors((current) => setOperationError(current, "search", null));
      try {
        const rows = await service.search(query, kind);
        if (!cancelled) {
          searchSuccessCountRef.current += 1;
          setItems(rows);
          setErrors((current) => setOperationError(current, "search", null));
          setErrors(clearLoad);
        }
      } catch (err) {
        if (!cancelled) {
          setItems([]);
          setErrors((current) =>
            setOperationError(current, "search", errorMessage(err)),
          );
        }
      }
    }
    void runSearch();
    return () => {
      cancelled = true;
    };
  }, [open, query, kind, service, reloadToken]);

  useEffect(() => {
    if (open) {
      searchRef.current?.focus();
    }
  }, [open]);

  useEffect(() => {
    if (!open) {
      return;
    }
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) {
    return null;
  }

  function stopPolling() {
    if (pollRef.current !== null) {
      window.clearInterval(pollRef.current);
      pollRef.current = null;
    }
    pollGenerationRef.current += 1;
  }

  async function updateSettings(patch: Partial<Settings>) {
    const requestId = settingsRequestRef.current + 1;
    settingsRequestRef.current = requestId;
    noteInteraction();
    setErrors((current) => setOperationError(current, "settings", null));
    try {
      const saved = await service.updateSettings(patch);
      if (requestId === settingsRequestRef.current) {
        setCompact(saved.compact);
        setTheme(saved.theme);
        setErrors((current) => setOperationError(current, "settings", null));
        setErrors(clearLoad);
      }
    } catch (err) {
      if (requestId === settingsRequestRef.current) {
        setErrors((current) =>
          setOperationError(current, "settings", errorMessage(err)),
        );
      }
    }
  }

  async function handleIndex() {
    if (indexing) {
      return;
    }
    stopPolling();
    const generation = pollGenerationRef.current;
    noteInteraction();
    setErrors((current) => setOperationError(current, "index", null));
    setStatus(null);
    setIndexing(true);
    setProgress({ indexed: 0, total: 0, phase: "scanning", error: null });
    let pollError: string | null = null;
    pollRef.current = window.setInterval(() => {
      void service
        .getProgress()
        .then((current) => {
          if (mountedRef.current && generation === pollGenerationRef.current) {
            if (pollError !== null) {
              pollError = null;
              setErrors((current) => setOperationError(current, "index", null));
            }
            setProgress(current);
          }
        })
        .catch((err) => {
          if (mountedRef.current && generation === pollGenerationRef.current) {
            pollError = errorMessage(err);
            setErrors((current) =>
              setOperationError(current, "index", pollError),
            );
          }
        });
    }, 150);
    try {
      const summary = await service.indexFolder(root);
      let finalProgress: ProgressInfo | null = null;
      try {
        finalProgress = await service.getProgress();
        pollError = null;
      } catch (err) {
        pollError = errorMessage(err);
      }
      stopPolling();
      if (mountedRef.current) {
        if (finalProgress) {
          setProgress(finalProgress);
        } else {
          setProgress({
            indexed: 0,
            total: 0,
            phase: "idle",
            error: pollError,
          });
        }
        setErrors((current) =>
          setOperationError(current, "index", pollError),
        );
        setStatus(
          `Indexed ${summary.entries} files (${summary.removals} removed)`,
        );
        setErrors(clearLoad);
        setReloadToken((token) => token + 1);
      }
    } catch (err) {
      stopPolling();
      let fallbackProgress: ProgressInfo | null = null;
      try {
        fallbackProgress = await service.getProgress();
      } catch {
        // The original indexing error is the useful message.
      }
      if (mountedRef.current) {
        setErrors((current) =>
          setOperationError(current, "index", errorMessage(err)),
        );
        if (fallbackProgress) {
          setProgress(fallbackProgress);
        }
      }
    } finally {
      stopPolling();
      if (mountedRef.current) {
        setIndexing(false);
      }
    }
  }

  async function handleOpen(item: IndexedFile) {
    setErrors((current) => setOperationError(current, "action", null));
    setStatus(null);
    try {
      await service.openFile(item.path);
      setStatus(`Opened ${item.name}`);
      setErrors((current) => setOperationError(current, "action", null));
      setErrors(clearLoad);
    } catch (err) {
      setErrors((current) =>
        setOperationError(current, "action", errorMessage(err)),
      );
    }
  }

  async function handleReveal(item: IndexedFile) {
    setErrors((current) => setOperationError(current, "action", null));
    setStatus(null);
    try {
      await service.revealFile(item.path);
      setStatus(`Revealed ${item.name}`);
      setErrors((current) => setOperationError(current, "action", null));
      setErrors(clearLoad);
    } catch (err) {
      setErrors((current) =>
        setOperationError(current, "action", errorMessage(err)),
      );
    }
  }

  return (
    <div style={overlayStyle} data-testid="palette-overlay" onClick={onClose}>
      <div
        style={panelStyle}
        data-testid="palette"
        onClick={(e) => e.stopPropagation()}
      >
        <div style={headerStyle}>
          <span>Search</span>
          <button type="button" onClick={onClose}>
            Close
          </button>
        </div>
        <input
          ref={searchRef}
          style={inputStyle}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search files"
          data-testid="palette-search"
        />
        <div style={filtersStyle} data-testid="palette-filters">
          {KIND_FILTERS.map((k) => (
            <button key={k} type="button" onClick={() => setKind(k)}>
              {k}
            </button>
          ))}
        </div>
        <label style={labelStyle}>
          <input
            type="checkbox"
            checked={compact}
            onChange={(e) => {
              const checked = e.target.checked;
              void updateSettings({ compact: checked });
            }}
          />
          Compact
        </label>
        <label style={labelStyle}>
          <select
            value={theme}
            onChange={(e) => {
              const next = e.target.value;
              if (next !== "light" && next !== "dark") {
                return;
              }
              void updateSettings({ theme: next });
            }}
          >
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select>
        </label>
        <div style={indexRowStyle}>
          <input
            style={inputStyle}
            value={root}
            onChange={(e) => setRoot(e.target.value)}
            placeholder="Folder path to index"
            data-testid="palette-root"
          />
          <button
            type="button"
            disabled={indexing}
            onClick={() => void handleIndex()}
            data-testid="palette-index"
          >
            {indexing ? "Indexing..." : "Index folder"}
          </button>
        </div>
        <div data-testid="palette-progress">{progressLabel(progress)}</div>
        {progress.error ? (
          <div data-testid="palette-progress-error">
            Last index error: {progress.error}
          </div>
        ) : null}
        {status ? <div data-testid="palette-status">{status}</div> : null}
        {Object.keys(errors).length > 0 ? (
          <div role="alert" data-testid="palette-error">
            {Object.entries(errors).map(([operation, message]) =>
              message ? (
                <div key={operation} data-testid={`palette-error-${operation}`}>
                  {message}
                </div>
              ) : null,
            )}
          </div>
        ) : null}
        <ResultList
          items={items}
          onOpen={(item) => void handleOpen(item)}
          onReveal={(item) => void handleReveal(item)}
        />
      </div>
    </div>
  );
}

const overlayStyle: CSSProperties = {
  position: "fixed",
  inset: 0,
  background: "rgba(0, 0, 0, 0.4)",
  display: "flex",
  alignItems: "center",
  justifyContent: "center",
};

const panelStyle: CSSProperties = {
  width: 480,
  maxWidth: "94vw",
  maxHeight: "92vh",
  overflowY: "auto",
  boxSizing: "border-box",
  background: "#fff",
  color: "#111",
  border: "1px solid #ccc",
  padding: 16,
};

const headerStyle: CSSProperties = {
  display: "flex",
  justifyContent: "space-between",
  alignItems: "center",
  marginBottom: 8,
};

const inputStyle: CSSProperties = {
  width: "100%",
  boxSizing: "border-box",
  marginBottom: 8,
};

const filtersStyle: CSSProperties = {
  display: "flex",
  gap: 8,
  marginBottom: 8,
};

const labelStyle: CSSProperties = {
  display: "block",
  marginBottom: 8,
};

const indexRowStyle: CSSProperties = {
  display: "flex",
  gap: 8,
  alignItems: "flex-start",
};
