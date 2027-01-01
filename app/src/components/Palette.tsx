import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { mockService } from "../services/mock";
import type { KindFilter, Settings } from "../services/mock";
import { ResultList } from "./ResultList";

interface PaletteProps {
  open: boolean;
  onClose: () => void;
}

const KIND_FILTERS: KindFilter[] = ["all", "file", "folder"];

export function Palette({ open, onClose }: PaletteProps) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [compact, setCompact] = useState(mockService.getSettings().compact);
  const [theme, setTheme] = useState<Settings["theme"]>(mockService.getSettings().theme);
  const searchRef = useRef<HTMLInputElement>(null);
  const progress = mockService.getProgress();
  const items = mockService.search(query, kind);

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

  return (
    <div style={overlayStyle} data-testid="palette-overlay" onClick={onClose}>
      <div style={panelStyle} data-testid="palette" onClick={(e) => e.stopPropagation()}>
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
              setCompact(e.target.checked);
              mockService.updateSettings({ compact: e.target.checked });
            }}
          />
          Compact
        </label>
        <label style={labelStyle}>
          <select
            value={theme}
            onChange={(e) => {
              const t = e.target.value as Settings["theme"];
              setTheme(t);
              mockService.updateSettings({ theme: t });
            }}
          >
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select>
        </label>
        <div data-testid="palette-progress">
          Index progress: {progress.indexed}/{progress.total} files
        </div>
        <ResultList items={items} />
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
  width: 320,
  background: "#fff",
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
